//! The rule for the names of the functions that a contract exports, checked on the instance: the
//! format of `check_function_name`.
//!
//! The Go host checked the names after creating the instance, over the list that the C API gives it
//! as one `|`-separated, NUL-terminated string. A name with NUL or `|` corrupted that list and hid
//! the exports after it. With the names checked here, every name in the list is plain, and the list
//! is complete.
//!
//! The check runs after the instance is created and the memory checks, where the host used to
//! verify the code, so every earlier error is still the one reported. The arity of the exported
//! functions, and the reserved and protected names, are still the host's.

use crate::executor_interface::{ExecutorError, check_function_name};
use log::trace;
use wasmer::Extern;

/// Checks the names of the exported functions of an instance, see the module docs.
pub(crate) fn check_exported_function_names(
    instance: &wasmer::Instance,
) -> Result<(), ExecutorError> {
    for (name, export) in instance.exports.iter() {
        if matches!(export, Extern::Function(_)) && check_function_name(name).is_err() {
            trace!("Smart contract exports an invalid function name ({name:?}), rejecting");
            // a name may contain NUL, which a message cannot
            return Err(format!(
                "invalid function (invalid name): {}",
                name.replace('\0', "\\0")
            )
            .into());
        }
    }
    Ok(())
}
