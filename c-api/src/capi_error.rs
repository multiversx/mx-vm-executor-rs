//! Read runtime errors.

// use crate::service::with_service;
use libc::{c_char, c_int};
use meta::capi_safe_unwind;

use multiversx_chain_vm_executor::CodedError;

use crate::{service_singleton::with_service, string_copy, string_length, vm_exec_result_t};

/// Reports an error of the executor: saves its message as the last error, and returns its code.
pub(crate) fn report_error(error: impl CodedError) -> vm_exec_result_t {
    with_service(|service| service.update_last_error_str(error.to_string()));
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

fn get_last_error_string() -> String {
    with_service(|service| service.get_last_error_string())
}
