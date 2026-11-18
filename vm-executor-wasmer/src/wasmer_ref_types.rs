//! Rejection of reference types (`funcref`, `externref`) in function signatures.
//!
//! Singlepass hits a `todo!` panic when compiling a function or import whose
//! signature has a reference-typed parameter or result (wasmer #5309, fixed
//! upstream by #5419). The raw-bytes check parses only the type section and
//! never compiles, so it can run before `Module::new`.

use crate::executor_interface::{ExecutorError, ServiceError};
use log::trace;
use wasmparser::{Parser, Payload, Type, TypeDef};

pub(crate) const REF_TYPES_NOT_ALLOWED: &str =
    "reference types in function signatures are not allowed in smart contracts";

fn is_ref_type(ty: &Type) -> bool {
    matches!(ty, Type::FuncRef | Type::ExternRef | Type::ExnRef)
}

fn reject() -> ExecutorError {
    trace!("Smart contract has reference types in a signature, rejecting");
    Box::new(ServiceError::new(REF_TYPES_NOT_ALLOWED))
}

/// Checks the type section of raw wasm bytes, without compiling.
///
/// Malformed bytes are not reported here: parsing stops and the module is left
/// for the compiler's own validation to reject with its usual error.
pub(crate) fn validate_no_ref_types_in_signatures(wasm_bytes: &[u8]) -> Result<(), ExecutorError> {
    for payload in Parser::new(0).parse_all(wasm_bytes) {
        match payload {
            Ok(Payload::TypeSection(mut reader)) => {
                for _ in 0..reader.get_count() {
                    match reader.read() {
                        Ok(TypeDef::Func(func_type)) => {
                            if func_type
                                .params
                                .iter()
                                .chain(func_type.returns.iter())
                                .any(is_ref_type)
                            {
                                return Err(reject());
                            }
                        }
                        Ok(_) => {}
                        Err(_) => return Ok(()),
                    }
                }
                // There is at most one type section.
                return Ok(());
            }
            Ok(_) => {}
            Err(_) => return Ok(()),
        }
    }
    Ok(())
}

/// Same check on an already built (e.g. deserialized) module.
pub(crate) fn validate_module_no_ref_types_in_signatures(
    module: &wasmer::Module,
) -> Result<(), ExecutorError> {
    let has_ref = module.info().signatures.values().any(|sig| {
        sig.params()
            .iter()
            .chain(sig.results().iter())
            .any(|ty| matches!(ty, wasmer::Type::FuncRef | wasmer::Type::ExternRef))
    });
    if has_ref {
        return Err(reject());
    }
    Ok(())
}
