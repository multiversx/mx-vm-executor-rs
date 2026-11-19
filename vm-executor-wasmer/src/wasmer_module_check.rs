//! Checks on the raw bytes of a module, before it is compiled.
//!
//! One pass over the module, with the wasmparser that the compiler uses, does all of these:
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
//!   here, it also saves compiling a module that is refused anyway. Modules that come from the
//!   cache are checked separately, on the deserialized module (`validate_no_start_function`).
//! * **reference types in function signatures** (`funcref`, `externref`), when
//!   `InstanceConfig::disallow_ref_params` is set. Singlepass hits a `todo!` panic compiling a
//!   function or import with such a signature (wasmer #5309, fixed upstream by #5419).
//!
//! Cached modules are not re-checked: they have been through the checks that were active when
//! they were compiled, and the host must drop the cache when the settings change.
//!
//! Malformed bytes are not reported here: parsing stops and the module is left for the compiler's
//! own validation to reject with its usual error.

use crate::executor_interface::{ExecutorError, InstanceConfig, ServiceError};
use crate::{Cost, get_opcode_cost};
use log::trace;
use wasmer::{CompileError, MiddlewareError, WasmError};
use wasmparser::{Parser, Payload, Type, TypeDef};

pub(crate) const START_FUNCTION_NOT_ALLOWED: &str = "start function is not allowed in smart contracts";

pub(crate) const REF_TYPES_NOT_ALLOWED: &str =
    "reference types in function signatures are not allowed in smart contracts";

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

/// Checks the module, without compiling it.
pub(crate) fn check_module(
    wasm_bytes: &[u8],
    instance_config: &InstanceConfig,
) -> Result<(), ExecutorError> {
    for payload in Parser::new(0).parse_all(wasm_bytes) {
        let Ok(payload) = payload else {
            return Ok(());
        };
        match payload {
            Payload::StartSection { .. } if instance_config.disallow_start_function => {
                return Err(reject_start_function());
            }
            Payload::TypeSection(mut reader) if instance_config.disallow_ref_params => {
                for _ in 0..reader.get_count() {
                    match reader.read() {
                        Ok(TypeDef::Func(func_type)) => {
                            if func_type
                                .params
                                .iter()
                                .chain(func_type.returns.iter())
                                .any(is_ref_type)
                            {
                                return Err(reject_ref_types());
                            }
                        }
                        Ok(_) => {}
                        Err(_) => return Ok(()),
                    }
                }
            }
            Payload::CodeSectionEntry(body) => {
                let Ok(mut operators) = body.get_operators_reader() else {
                    return Ok(());
                };
                while !operators.eof() {
                    let Ok(operator) = operators.read() else {
                        return Ok(());
                    };
                    if matches!(get_opcode_cost(&operator, instance_config), Cost::Illegal) {
                        return Err(reject_operator(&operator));
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}
