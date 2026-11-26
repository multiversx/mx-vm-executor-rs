//! Read runtime errors.

// use crate::service::with_service;
use libc::{c_char, c_int};
use meta::capi_safe_unwind;

use multiversx_chain_vm_executor::CodedError;

use crate::{service_singleton::with_service, string_copy, string_length, vm_exec_result_t};

/// Reports an error of the executor: saves its legacy and short messages as the last error, and
/// returns its code. The host picks the message (the short one with
/// `InstanceConfig::centralized_errors`).
pub(crate) fn report_error(error: impl CodedError) -> vm_exec_result_t {
    with_service(|service| {
        service.update_last_error(error.legacy_message(), error.short_message().to_string())
    });
    error.code()
}

/// Gets the length in bytes of the last error if any.
///
/// This can be used to dynamically allocate a buffer with the correct number of
/// bytes needed to store a message.
///
/// Returns 0 if the call panics: a negative length would make the host allocate a negative-sized
/// buffer.
#[unsafe(no_mangle)]
#[capi_safe_unwind(0)]
pub extern "C" fn vm_exec_last_error_length() -> c_int {
    string_length(get_last_error_string())
}

/// Gets the last error message if any into the provided buffer
/// `buffer` up to the given `length`.
///
/// The `length` parameter must be large enough to store the last
/// error message. Ideally, the value should come from
/// `wasmer_last_error_length()`.
///
/// The function returns the length of the string in bytes, `-1` if an
/// error occurs. Potential errors are:
///
///  * The buffer is a null pointer,
///  * The buffer is too small to hold the error message.
///
/// Note: The error message always has a trailing null character.
///
/// # Safety
///
/// C API function, works with raw object pointers.
#[unsafe(no_mangle)]
#[capi_safe_unwind(-1)]
pub unsafe extern "C" fn vm_exec_last_error_message(
    dest_buffer: *mut c_char,
    dest_buffer_len: c_int,
) -> c_int {
    unsafe { string_copy(get_last_error_string(), dest_buffer, dest_buffer_len) }
}

/// Gets the short message of the last error into the provided buffer, `buffer` up to the given
/// `length`, with a trailing null character: see `CodedError::short_message`. A buffer of
/// `VM_EXEC_SHORT_MESSAGE_BUFFER_LEN` bytes holds any short message.
///
/// The short message is empty for an error of the C API itself, or a panic: the host then has
/// only the code, and the last error message.
///
/// The function returns the number of bytes written, the null character included (0 when the
/// short message is empty), `-1` if an error occurs: the buffer is a null pointer, or too small.
///
/// # Safety
///
/// C API function, works with raw object pointers.
#[unsafe(no_mangle)]
#[capi_safe_unwind(-1)]
pub unsafe extern "C" fn vm_exec_last_error_short_message(
    dest_buffer: *mut c_char,
    dest_buffer_len: c_int,
) -> c_int {
    let short_message = with_service(|service| service.get_last_error_short_string());
    if short_message.is_empty() {
        return 0;
    }
    unsafe { string_copy(short_message, dest_buffer, dest_buffer_len) }
}

/// The size of a buffer that holds any short message, with its trailing null character
/// (`MAX_SHORT_MESSAGE_LEN` + 1, checked by a test).
pub const VM_EXEC_SHORT_MESSAGE_BUFFER_LEN: c_int = 128;

fn get_last_error_string() -> String {
    with_service(|service| service.get_last_error_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use multiversx_chain_vm_executor::{InstanceCreationError, MAX_SHORT_MESSAGE_LEN};

    #[test]
    fn the_buffer_holds_any_short_message() {
        assert_eq!(
            VM_EXEC_SHORT_MESSAGE_BUFFER_LEN as usize,
            MAX_SHORT_MESSAGE_LEN + 1
        );
    }

    /// A reported error keeps both messages; an error without a code keeps none of the short one.
    #[test]
    fn both_messages_are_reported() {
        let code = report_error(InstanceCreationError::EmptyCode);
        assert_eq!(code, 219);
        assert_eq!(get_last_error_string(), "contract code is empty");
        let mut buffer = [0 as c_char; VM_EXEC_SHORT_MESSAGE_BUFFER_LEN as usize];
        let written = unsafe {
            vm_exec_last_error_short_message(buffer.as_mut_ptr(), VM_EXEC_SHORT_MESSAGE_BUFFER_LEN)
        };
        let short = unsafe { std::ffi::CStr::from_ptr(buffer.as_ptr()) };
        assert_eq!(
            short.to_str().unwrap(),
            "could not create wasmer instance: empty code"
        );
        assert_eq!(written as usize, short.to_bytes().len() + 1);

        with_service(|service| service.update_last_error_str("ptr is null".to_string()));
        let written = unsafe {
            vm_exec_last_error_short_message(buffer.as_mut_ptr(), VM_EXEC_SHORT_MESSAGE_BUFFER_LEN)
        };
        assert_eq!(written, 0);
    }
}
