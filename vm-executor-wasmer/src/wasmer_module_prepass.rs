//! The prepass: one pass over the raw bytes of a module, before it is compiled, that refuses what
//! must never reach the compiler and learns what the compiler's middlewares need.
//!
//! It reads the module with the wasmparser that the compiler uses, once, and does all of this:
//!
//! * the **opcode whitelist**: every operator of every function body must have a cost in the
//!   opcode version of the instance config. The metering middleware applies the same rule while
//!   compiling, but by then the validator has already run, so the error depended on the
//!   validator's features (e.g. "tail calls support is not enabled"), and Singlepass had already
//!   started to generate code, where some inputs panic. Checking first gives one error for every
//!   forbidden opcode, whatever the compiler thinks of it, and keeps such opcodes away from
//!   Singlepass. The error is the same one that the middleware raises.
//! * the **start function** (section id 8), when `InstanceConfig::disallow_start_function` is
//!   set. The engine runs it as part of instantiation, so it must never get that far. Found
//!   here, it also saves compiling a module that is refused anyway.
//! * **reference types in function signatures** (`funcref`, `externref`), when
//!   `InstanceConfig::disallow_ref_params` is set. Singlepass hits a `todo!` panic compiling a
//!   function or import with such a signature (wasmer #5309, fixed upstream by #5419). Locals of
//!   such a type (`(local externref)`) are refused too, with the same flag: they are a feature of
//!   the same proposal, and a contract has no use for them.
//! * **imports other than functions** (table, memory, global): always. The import object only
//!   provides functions, so instantiation would refuse them anyway ("unknown import"); this
//!   makes the rule explicit and refuses them before compiling.
//! * **table declarations**: always. The element type must be `funcref`, and a maximum must be
//!   declared, no smaller than the minimum and at most [`MAX_TABLE_ELEMENTS`]. The validator of the
//!   wasmparser fork already caps the number of tables (1) and the minimum (10_000); the maximum
//!   only matters if tables could grow, which the opcode whitelist forbids. These are the rules
//!   of the Go VM validator (`verifyTableSection`, `verifyImportSection`), which applies them on
//!   deploy and upgrade only.
//!
//! What it learns is returned as a [`PrepassResult`]: for now the [`StackLimitPlan`], which says
//! whether the stack limit is off (`StackModelVersion::Unconstrained`), or on with the stack model
//! and the frame weight of every function of the module (see `wasmer_stack_frames`), computed in
//! the same pass. When the weights cannot be computed (malformed bytes, an operator without a stack
//! effect) the plan is `Unavailable`, and the stack limit middleware refuses to compile the module:
//! a module is never compiled with the limit on and no weights.
//!
//! Only a cache miss pays for the prepass. Cached modules are not checked again: they have been
//! through the checks that were active when they were compiled, and the host must drop the cache
//! when the settings change.
//!
//! Malformed bytes are not reported here: parsing stops and the module is left for the compiler's
//! own validation to reject with its usual error.

use crate::executor_interface::ModuleStackModel;
use crate::executor_interface::{
    ExecutorError, InstanceConfig, MAX_TABLE_ELEMENTS, ServiceError, StackModelVersion,
};
use crate::wasmer_stack_frames::FrameTableBuilderAdapter;
use crate::{Cost, get_opcode_cost};
use log::trace;
use wasmer::{CompileError, MiddlewareError, WasmError};
use wasmparser::{ImportSectionEntryType, Parser, Payload, TableType, Type, TypeDef};

pub(crate) const START_FUNCTION_NOT_ALLOWED: &str =
    "start function is not allowed in smart contracts";

pub(crate) const REF_TYPES_NOT_ALLOWED: &str =
    "reference types in function signatures are not allowed in smart contracts";

pub(crate) const NON_FUNCTION_IMPORT_NOT_ALLOWED: &str =
    "only function imports are allowed in smart contracts";

fn is_ref_type(ty: &Type) -> bool {
    matches!(ty, Type::FuncRef | Type::ExternRef | Type::ExnRef)
}

pub(crate) fn reject_start_function() -> ExecutorError {
    trace!("Smart contract declares a start function, rejecting");
    Box::new(ServiceError::new(START_FUNCTION_NOT_ALLOWED))
}

fn reject_ref_types() -> ExecutorError {
    trace!("Smart contract has reference types in a signature, rejecting");
    Box::new(ServiceError::new(REF_TYPES_NOT_ALLOWED))
}

fn reject_non_function_import(kind: &str) -> ExecutorError {
    trace!("Smart contract imports a {kind}, rejecting");
    Box::new(ServiceError::new(NON_FUNCTION_IMPORT_NOT_ALLOWED))
}

/// Checks one table declaration, see the module docs.
fn check_table(table: &TableType) -> Result<(), ExecutorError> {
    let message = if table.element_type != Type::FuncRef {
        "table element type must be funcref"
    } else {
        match table.limits.maximum {
            None => "table must declare a maximum size",
            Some(max) if table.limits.initial > max => "table minimum exceeds its maximum",
            Some(max) if max > MAX_TABLE_ELEMENTS => "table maximum exceeds the allowed limit",
            Some(_) => return Ok(()),
        }
    };
    trace!("Smart contract declares an invalid table ({table:?}), rejecting");
    Err(Box::new(ServiceError::new(message)))
}

/// The error of the metering middleware for an operator that has no cost, so that the check
/// reports the same text as before it existed.
fn reject_operator(operator: &dyn std::fmt::Debug) -> ExecutorError {
    trace!("Smart contract uses an operator that is not allowed, rejecting");
    Box::new(CompileError::Wasm(WasmError::Middleware(
        MiddlewareError::new(
            "metering_middleware",
            format!("Unsupported operator: {operator:?}"),
        ),
    )))
}

/// What the check learned about the stack of a module.
#[derive(Debug, Default)]
pub(crate) enum StackLimitPlan {
    /// The stack model is off (`StackModelVersion::Unconstrained`): no limit is compiled in.
    #[default]
    Unconstrained,
    /// The model of the version, with the frame weight of every function of the module.
    Enforced(ModuleStackModel),
    /// The stack model is on, but the weights could not be computed (malformed bytes, an operator
    /// without a stack effect). The module is not compiled with limits on, nor without them.
    Unavailable,
}

/// What the check learns about a module that passed it.
#[derive(Debug, Default)]
pub(crate) struct PrepassResult {
    pub stack_limit: StackLimitPlan,
}

/// Checks the module, without compiling it.
pub(crate) fn prepass_module(
    wasm_bytes: &[u8],
    instance_config: &InstanceConfig,
) -> Result<PrepassResult, ExecutorError> {
    // `None` when the stack model is disabled, or after a failure
    let mut frame_weights = FrameTableBuilderAdapter::new(instance_config.stack_model_version);
    let mut parsed_to_the_end = true;

    for payload in Parser::new(0).parse_all(wasm_bytes) {
        let Ok(payload) = payload else {
            parsed_to_the_end = false;
            break;
        };
        match payload {
            Payload::StartSection { .. } if instance_config.disallow_start_function => {
                return Err(reject_start_function());
            }
            Payload::TypeSection(mut reader) => {
                for _ in 0..reader.get_count() {
                    match reader.read() {
                        Ok(TypeDef::Func(func_type)) => {
                            if instance_config.disallow_ref_params
                                && func_type
                                    .params
                                    .iter()
                                    .chain(func_type.returns.iter())
                                    .any(is_ref_type)
                            {
                                return Err(reject_ref_types());
                            }
                            if let Some(weights) = frame_weights.as_mut() {
                                weights.add_type(func_type.params.len(), func_type.returns.len());
                            }
                        }
                        Ok(_) => {}
                        Err(_) => {
                            parsed_to_the_end = false;
                            break;
                        }
                    }
                }
            }
            Payload::ImportSection(mut reader) => {
                for _ in 0..reader.get_count() {
                    let Ok(import) = reader.read() else {
                        parsed_to_the_end = false;
                        break;
                    };
                    match import.ty {
                        ImportSectionEntryType::Function(type_index) => {
                            if let Some(weights) = frame_weights.as_mut() {
                                weights.add_imported_function(type_index);
                            }
                        }
                        ImportSectionEntryType::Table(_) => {
                            return Err(reject_non_function_import("table"));
                        }
                        ImportSectionEntryType::Memory(_) => {
                            return Err(reject_non_function_import("memory"));
                        }
                        ImportSectionEntryType::Global(_) => {
                            return Err(reject_non_function_import("global"));
                        }
                        _ => return Err(reject_non_function_import("non-function item")),
                    }
                }
            }
            Payload::TableSection(mut reader) => {
                for _ in 0..reader.get_count() {
                    let Ok(table) = reader.read() else {
                        parsed_to_the_end = false;
                        break;
                    };
                    check_table(&table)?;
                }
            }
            Payload::FunctionSection(mut reader) => {
                if let Some(weights) = frame_weights.as_mut() {
                    for _ in 0..reader.get_count() {
                        match reader.read() {
                            Ok(type_index) => weights.add_defined_function(type_index),
                            Err(_) => {
                                parsed_to_the_end = false;
                                break;
                            }
                        }
                    }
                }
            }
            Payload::CodeSectionEntry(body) => {
                if instance_config.disallow_ref_params {
                    let Ok(mut locals) = body.get_locals_reader() else {
                        parsed_to_the_end = false;
                        break;
                    };
                    let mut readable = true;
                    for _ in 0..locals.get_count() {
                        match locals.read() {
                            Ok((_, ty)) if is_ref_type(&ty) => return Err(reject_ref_types()),
                            Ok(_) => {}
                            Err(_) => {
                                readable = false;
                                break;
                            }
                        }
                    }
                    if !readable {
                        parsed_to_the_end = false;
                        break;
                    }
                }
                let Ok(mut operators) = body.get_operators_reader() else {
                    parsed_to_the_end = false;
                    break;
                };
                let mut readable = true;
                while !operators.eof() {
                    let Ok(operator) = operators.read() else {
                        readable = false;
                        break;
                    };
                    if matches!(get_opcode_cost(&operator, instance_config), Cost::Illegal) {
                        return Err(reject_operator(&operator));
                    }
                }
                if !readable {
                    parsed_to_the_end = false;
                    break;
                }
                if let Some(weights) = frame_weights.as_mut()
                    && let Err(message) = weights.add_body(&body)
                {
                    trace!("No frame weights for the module: {message}");
                    frame_weights = None;
                }
            }
            _ => {}
        }
    }

    let stack = match (instance_config.stack_model_version, frame_weights) {
        (StackModelVersion::Unconstrained, _) => StackLimitPlan::Unconstrained,
        (_, Some(weights)) if parsed_to_the_end => match weights.finish() {
            Ok(module_stack_model) => StackLimitPlan::Enforced(module_stack_model),
            Err(_) => StackLimitPlan::Unavailable,
        },
        _ => StackLimitPlan::Unavailable,
    };
    Ok(PrepassResult { stack_limit: stack })
}
