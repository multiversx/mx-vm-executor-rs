//! The prepass: one pass over the raw bytes of a module, before it is compiled, that refuses what
//! must never reach the compiler and learns what the compiler's middlewares need.
//!
//! It reads the module with the wasmparser that the compiler uses, once, and does all of this:
//!
//! * the **binary format**: the bytes must start with the wasm magic and version 1. Anything
//!   else is refused before it is parsed. WebAssembly text never gets here: [`binary_module`]
//!   runs first, and either refuses it (`InstanceConfig::disallow_text_format`) or assembles it,
//!   as Wasmer's `Module::new` used to. The compiler is called with `Module::from_binary` on the
//!   same bytes, which never converts anything, so the bytes compiled are always the bytes
//!   checked here.
//! * **fail closed**: every section and entry that the checks below read must parse. Bytes that
//!   cannot be parsed are refused here ("malformed contract code: ..."), never left to a later
//!   stage, so that no check is skipped because the parser stopped early.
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
//! * **`v128`** (SIMD), when `InstanceConfig::disallow_v128_declarations` is set, wherever a value type can appear: function and import signatures,
//!   globals, locals, block types and typed `select`. No SIMD opcode is on the whitelist, but a
//!   module can declare the type without using an opcode, and Singlepass does not handle it:
//!   it panics on some declarations, and on arm64 even compiles differently from x86_64
//!   (the trampoline of an unused `v128` signature panics only there). SIMD is also turned off in
//!   the features of the engine, with the same flag. Like the float opcodes, `v128` has no place in a contract.
//! * **`f32`/`f64`**, when `InstanceConfig::disallow_float_declarations` is set, in the same places as
//!   `v128`. The float opcodes are not on the whitelist, so a declared float is never used.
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
//! * the **function limits** of the stack model (`FunctionLimits`), when the stack model is on:
//!   every function must be at most `max_frame_weight` heavy (so that no frame that can run,
//!   the entry function included, is larger than the budget), have at most `max_control_depth`
//!   blocks open at once, and hold at most `max_open_block_state` in its open blocks (Singlepass
//!   copies its machine state at every block and keeps the copy until the block ends, so this
//!   bounds the memory of the compilation). They are checked while the frame weights are computed,
//!   and the module is refused at the first function over a limit.
//!
//! * the **`memory.grow` count**: at most [`MAX_MEMORY_GROW_INSTRUCTIONS`] in the module, reachable
//!   or not. The opcode control middleware counts them too, but its counter is shared by the
//!   functions that Singlepass compiles in parallel, so which function crossed the limit, and so
//!   which error came back when another function failed too, depended on the threads. The error
//!   is the one the middleware raises ("memory.grow limit exceeded").
//!
//! What it learns is returned as a [`PrepassResult`]: for now the [`StackLimitPlan`], which says
//! whether the stack limit is off (`StackModelVersion::Unconstrained`), or on with the stack model
//! and the frame weight of every function of the module (see `wasmer_stack_frames`), computed in
//! the same pass. When the stack model is on and the weights cannot be computed (an operator
//! without a stack effect, an inconsistent module), the module is refused here, whatever the
//! number of functions it defines: a module is never compiled with the limit on and no weights.
//!
//! Only a cache miss pays for the prepass. Cached modules are not checked again: they have been
//! through the checks that were active when they were compiled, and the host must drop the cache
//! when the settings change.
//!
//! Sections the checks do not read (exports, data, ...) are only framed by the parser;
//! their content is validated by the compiler, which compiles exactly these bytes.

use crate::executor_interface::{
    ExecutorError, InstanceConfig, MAX_MEMORY_GROW_INSTRUCTIONS, MAX_TABLE_ELEMENTS, ServiceError,
    StackModelVersion,
};
use crate::executor_interface::{ModuleStackModel, StackModelError};
use crate::wasmer_opcode_control::{MEMORY_GROW_LIMIT_EXCEEDED, MEMORY_GROW_LIMIT_MIDDLEWARE};
use crate::wasmer_stack_frames::FrameTableBuilderAdapter;
use crate::{Cost, get_opcode_cost};
use log::trace;
use std::borrow::Cow;
use wasmer::{CompileError, MiddlewareError, WasmError};
use wasmparser::{
    ImportSectionEntryType, Operator, Parser, Payload, TableType, Type, TypeDef, TypeOrFuncType,
};

pub(crate) const START_FUNCTION_NOT_ALLOWED: &str =
    "start function is not allowed in smart contracts";

pub(crate) const REF_TYPES_NOT_ALLOWED: &str =
    "reference types in function signatures are not allowed in smart contracts";

pub(crate) const V128_NOT_ALLOWED: &str = "v128 (SIMD) types are not allowed in smart contracts";

pub(crate) const FLOAT_NOT_ALLOWED: &str = "float types are not allowed in smart contracts";

pub(crate) const NON_FUNCTION_IMPORT_NOT_ALLOWED: &str =
    "only function imports are allowed in smart contracts";

pub(crate) const NOT_BINARY_WASM: &str =
    "contract code is not a binary WebAssembly module (magic and version 1 expected)";

pub(crate) const MALFORMED_MODULE: &str = "malformed contract code";

pub(crate) const FUNCTION_OVER_LIMIT: &str =
    "contract function is over the limits of the stack model";

pub(crate) const NO_FRAME_WEIGHTS: &str =
    "no frame weights for the contract: stack limits cannot be applied";

/// The magic (`\0asm`) and the version (1) that every binary module starts with.
const WASM_BINARY_HEADER: [u8; 8] = *b"\0asm\x01\0\0\0";

fn is_ref_type(ty: &Type) -> bool {
    matches!(ty, Type::FuncRef | Type::ExternRef | Type::ExnRef)
}

fn reject_float() -> ExecutorError {
    trace!("Smart contract uses a float type, rejecting");
    Box::new(ServiceError::new(FLOAT_NOT_ALLOWED))
}

fn reject_v128() -> ExecutorError {
    trace!("Smart contract uses the v128 type, rejecting");
    Box::new(ServiceError::new(V128_NOT_ALLOWED))
}

/// Checks a value type found in a signature, a global, a local, a block or a typed select.
fn check_value_type(ty: &Type, instance_config: &InstanceConfig) -> Result<(), ExecutorError> {
    if instance_config.disallow_v128_declarations && *ty == Type::V128 {
        return Err(reject_v128());
    }
    if instance_config.disallow_float_declarations && matches!(ty, Type::F32 | Type::F64) {
        return Err(reject_float());
    }
    if instance_config.disallow_ref_params && is_ref_type(ty) {
        return Err(reject_ref_types());
    }
    Ok(())
}

/// The value type that an operator declares, if any: the result of a block, loop or if, or
/// the type of a typed select.
fn operator_value_type<'a>(operator: &'a Operator) -> Option<&'a Type> {
    match operator {
        Operator::Block { ty } | Operator::Loop { ty } | Operator::If { ty } => match ty {
            TypeOrFuncType::Type(ty) => Some(ty),
            _ => None,
        },
        Operator::TypedSelect { ty } => Some(ty),
        _ => None,
    }
}

pub(crate) fn reject_start_function() -> ExecutorError {
    trace!("Smart contract declares a start function, rejecting");
    Box::new(ServiceError::new(START_FUNCTION_NOT_ALLOWED))
}

fn reject_not_binary() -> ExecutorError {
    trace!("Smart contract is not a binary wasm module, rejecting");
    Box::new(ServiceError::new(NOT_BINARY_WASM))
}

fn reject_malformed(error: impl std::fmt::Display) -> ExecutorError {
    trace!("Smart contract cannot be parsed ({error}), rejecting");
    format!("{MALFORMED_MODULE}: {error}").into()
}

fn reject_no_frame_weights(message: &dyn std::fmt::Display) -> ExecutorError {
    trace!("No frame weights for the module ({message}), rejecting");
    format!("{NO_FRAME_WEIGHTS} ({message})").into()
}

fn reject_function_over_limit(error: &StackModelError) -> ExecutorError {
    trace!("Smart contract has a function over the limits ({error}), rejecting");
    format!("{FUNCTION_OVER_LIMIT}: {error}").into()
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
    /// With the stack model on, this is the only plan: a module whose weights cannot be computed
    /// is refused by the prepass.
    Enforced(ModuleStackModel),
}

/// What the check learns about a module that passed it.
#[derive(Debug, Default)]
pub(crate) struct PrepassResult {
    pub stack_limit: StackLimitPlan,
}

/// The error of the opcode control middleware for one `memory.grow` too many, so that the check
/// reports the same text as before it existed.
fn reject_memory_grow() -> ExecutorError {
    trace!("Smart contract has too many memory.grow instructions, rejecting");
    Box::new(CompileError::Wasm(WasmError::Middleware(
        MiddlewareError::new(MEMORY_GROW_LIMIT_MIDDLEWARE, MEMORY_GROW_LIMIT_EXCEEDED),
    )))
}

/// The binary module that the prepass checks and the compiler compiles.
///
/// With `disallow_text_format`, bytes that do not start with the wasm magic and version 1 are
/// refused. Without it (the legacy behaviour), what does not start with the wasm magic is
/// assembled as WebAssembly text, exactly as Wasmer's `Module::new` did with its `wat` feature
/// (same function, same error), and the result is what gets checked and compiled; binary input
/// is returned as it is.
pub(crate) fn binary_module<'a>(
    wasm_bytes: &'a [u8],
    instance_config: &InstanceConfig,
) -> Result<Cow<'a, [u8]>, ExecutorError> {
    if instance_config.disallow_text_format {
        if !wasm_bytes.starts_with(&WASM_BINARY_HEADER) {
            return Err(reject_not_binary());
        }
        return Ok(Cow::Borrowed(wasm_bytes));
    }
    wat::parse_bytes(wasm_bytes).map_err(|e| {
        trace!("Smart contract is neither binary nor valid text ({e}), rejecting");
        Box::new(CompileError::Wasm(WasmError::Generic(format!(
            "Error when converting wat: {e}"
        )))) as ExecutorError
    })
}

/// Reads the next item of a section, or refuses the module.
fn read_or_reject<T, E: std::fmt::Display>(item: Result<T, E>) -> Result<T, ExecutorError> {
    item.map_err(reject_malformed)
}

/// Checks the module, without compiling it.
pub(crate) fn prepass_module(
    wasm_bytes: &[u8],
    instance_config: &InstanceConfig,
) -> Result<PrepassResult, ExecutorError> {
    // Binary modules only (text has been refused or assembled by `binary_module`): anything else
    // is refused here, before the parser.
    if !wasm_bytes.starts_with(&WASM_BINARY_HEADER) {
        return Err(reject_not_binary());
    }

    // `None` when the stack model is disabled, or after a failure
    let mut frame_weights = FrameTableBuilderAdapter::new(instance_config.stack_model_version);
    let mut frame_weights_error = None;
    let mut memory_grow_count = 0usize;

    for payload in Parser::new(0).parse_all(wasm_bytes) {
        match read_or_reject(payload)? {
            Payload::StartSection { .. } if instance_config.disallow_start_function => {
                return Err(reject_start_function());
            }
            Payload::TypeSection(mut reader) => {
                for _ in 0..reader.get_count() {
                    if let TypeDef::Func(func_type) = read_or_reject(reader.read())? {
                        for ty in func_type.params.iter().chain(func_type.returns.iter()) {
                            check_value_type(ty, instance_config)?;
                        }
                        if let Some(weights) = frame_weights.as_mut() {
                            weights.add_type(func_type.params.len(), func_type.returns.len());
                        }
                    }
                }
            }
            Payload::ImportSection(mut reader) => {
                for _ in 0..reader.get_count() {
                    let import = read_or_reject(reader.read())?;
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
            Payload::GlobalSection(mut reader) => {
                for _ in 0..reader.get_count() {
                    let global = read_or_reject(reader.read())?;
                    check_value_type(&global.ty.content_type, instance_config)?;
                }
            }
            Payload::TableSection(mut reader) => {
                for _ in 0..reader.get_count() {
                    check_table(&read_or_reject(reader.read())?)?;
                }
            }
            Payload::FunctionSection(mut reader) => {
                for _ in 0..reader.get_count() {
                    let type_index = read_or_reject(reader.read())?;
                    if let Some(weights) = frame_weights.as_mut() {
                        weights.add_defined_function(type_index);
                    }
                }
            }
            Payload::CodeSectionEntry(body) => {
                let mut locals = read_or_reject(body.get_locals_reader())?;
                for _ in 0..locals.get_count() {
                    let (_, ty) = read_or_reject(locals.read())?;
                    check_value_type(&ty, instance_config)?;
                }
                let mut operators = read_or_reject(body.get_operators_reader())?;
                while !operators.eof() {
                    let operator = read_or_reject(operators.read())?;
                    if let Some(ty) = operator_value_type(&operator) {
                        check_value_type(ty, instance_config)?;
                    }
                    if matches!(get_opcode_cost(&operator, instance_config), Cost::Illegal) {
                        return Err(reject_operator(&operator));
                    }
                    if matches!(operator, Operator::MemoryGrow { .. }) {
                        memory_grow_count += 1;
                        if memory_grow_count > MAX_MEMORY_GROW_INSTRUCTIONS {
                            return Err(reject_memory_grow());
                        }
                    }
                }
                if let Some(weights) = frame_weights.as_mut()
                    && let Err(error) = weights.add_body(&body)
                {
                    // a valid module that the limits refuse: no point reading further
                    if error.is_limit_exceeded() {
                        return Err(reject_function_over_limit(&error));
                    }
                    frame_weights_error = Some(error.to_string());
                    frame_weights = None;
                }
            }
            // Never valid in a contract: a section id the parser does not know, and the
            // module-linking payloads, whose nested modules the checks above would not see.
            Payload::UnknownSection { id, .. } => {
                return Err(reject_malformed(format!("unknown section id {id}")));
            }
            Payload::AliasSection(_)
            | Payload::InstanceSection(_)
            | Payload::ModuleSectionStart { .. }
            | Payload::ModuleSectionEntry { .. } => {
                return Err(reject_malformed(
                    "module linking sections are not supported",
                ));
            }
            _ => {}
        }
    }

    if instance_config.stack_model_version == StackModelVersion::Unconstrained {
        return Ok(PrepassResult {
            stack_limit: StackLimitPlan::Unconstrained,
        });
    }
    // The stack model is on: the module is compiled with the weights of all of its functions,
    // or not at all, however many functions it defines.
    let module_stack_model = match frame_weights {
        Some(weights) => weights.finish().map_err(|e| reject_no_frame_weights(&e))?,
        None => {
            let message = frame_weights_error.unwrap_or_else(|| "stack model unavailable".into());
            return Err(reject_no_frame_weights(&message));
        }
    };
    Ok(PrepassResult {
        stack_limit: StackLimitPlan::Enforced(module_stack_model),
    })
}
