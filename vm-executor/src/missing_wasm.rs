use crate::{ForeignMessage, InstanceCreationError};

/// Recognizes the placeholder that test frameworks put in place of a wasm file they could not
/// find: bytes starting with `MISSING:`, followed by the path.
///
/// Executors call it before compiling, so that such a contract fails with
/// [`InstanceCreationError::ContractNotAvailable`] (`Contract MISSING:{path}`) rather than
/// with a compilation error about bytes that were never wasm.
pub fn check_missing_wasm(wasm_bytes: &[u8]) -> Result<(), InstanceCreationError> {
    if wasm_bytes.starts_with("MISSING:".as_bytes()) {
        Err(InstanceCreationError::ContractNotAvailable(ForeignMessage(
            format!("Contract {}", String::from_utf8_lossy(wasm_bytes)),
        )))
    } else {
        Ok(())
    }
}
