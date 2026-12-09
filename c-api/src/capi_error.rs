//! The errors of the C API functions.
//!
//! A function that can fail returns a [`vm_exec_result_t`]: [`crate::VM_EXEC_OK`], or the code of
//! the error. On failure, it writes the error in two places:
//!
//! * its short message (`CodedError::short_message`), in the [`vm_exec_error_t`] that the caller
//!   passes as the last argument: for the VM, which may pass it on to contracts;
//! * its long message (the `Display` of the error, with the details), as the last error of the
//!   thread (`vm_exec_last_error_message`): for logs.

use libc::{c_char, c_int};
use meta::capi_safe_unwind;

use multiversx_chain_vm_executor::CodedError;

use crate::{service_singleton::with_service, string_copy, string_length, vm_exec_result_t};

/// The size of the buffer of [`vm_exec_error_t`], with its trailing null character. Any short
/// message fits (`MAX_SHORT_MESSAGE_LEN` + 1, checked by a test).
pub const VM_EXEC_MESSAGE_BUFFER_LEN: usize = 128;

/// The short message of an error of the C API itself (`VM_EXEC_ERROR`): a null pointer, an
/// argument that cannot be converted.
pub const C_API_ERROR_SHORT_MESSAGE: &str = "executor C API error: invalid argument";

/// The short message of a panic (`VM_EXEC_PANIC`), contained at the C API boundary.
pub const PANIC_SHORT_MESSAGE: &str = "executor C API error: panic";

/// The short message of the error of a failed call, null-terminated, written by the function in
/// a struct that the caller provides. Written on failure only. The caller may pass a null pointer.
#[allow(non_camel_case_types)]
#[repr(C)]
pub struct vm_exec_error_t {
    pub short_message: [c_char; 128],
}

/// Writes the short message to `error`, if not null, null-terminated, cut to fit.
fn write_short_message(error: *mut vm_exec_error_t, short_message: &str) {
    let Some(error) = (unsafe { error.as_mut() }) else {
        return;
    };
    let mut end = short_message.len().min(VM_EXEC_MESSAGE_BUFFER_LEN - 1);
    while !short_message.is_char_boundary(end) {
        end -= 1;
    }
    let text = &short_message.as_bytes()[..end];
    for (dest, byte) in error.short_message.iter_mut().zip(text) {
        *dest = *byte as c_char;
    }
    error.short_message[end] = 0;
}

/// Writes an error in both places: the short message in `error`, the long one as the last error.
fn write_error(error: *mut vm_exec_error_t, long_message: String, short_message: &str) {
    with_service(|service| service.update_last_error_str(long_message));
    write_short_message(error, short_message);
}

/// Reports an error of the executor, and returns its code.
pub(crate) fn report_error(
    error: *mut vm_exec_error_t,
    coded: impl CodedError,
) -> vm_exec_result_t {
    write_error(error, coded.to_string(), &coded.short_message().to_string());
    coded.code().as_u32()
}

/// Reports an error of the C API itself, and returns its code (`VM_EXEC_ERROR`).
pub(crate) fn report_c_api_error(error: *mut vm_exec_error_t, message: &str) -> vm_exec_result_t {
    write_error(error, message.to_string(), C_API_ERROR_SHORT_MESSAGE);
    crate::VM_EXEC_ERROR
}

/// Reports a panic (see `capi_safe_unwind`). Without an error argument, `error` is null and only
/// the last error is written.
pub fn report_panic(error: *mut vm_exec_error_t, message: &str) {
    write_error(error, format!("panic: {message}"), PANIC_SHORT_MESSAGE);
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

pub(crate) fn get_last_error_string() -> String {
    with_service(|service| service.get_last_error_string())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use multiversx_chain_vm_executor::{
        ForeignMessage, InstanceCreationError, MAX_SHORT_MESSAGE_LEN,
    };
    use std::ffi::CStr;

    pub(crate) fn new_error() -> vm_exec_error_t {
        vm_exec_error_t {
            short_message: [0; VM_EXEC_MESSAGE_BUFFER_LEN],
        }
    }

    pub(crate) fn short_message(error: &vm_exec_error_t) -> String {
        unsafe { CStr::from_ptr(error.short_message.as_ptr()) }
            .to_str()
            .unwrap()
            .to_string()
    }

    #[test]
    fn the_buffer_holds_any_short_message() {
        assert_eq!(VM_EXEC_MESSAGE_BUFFER_LEN, MAX_SHORT_MESSAGE_LEN + 1);
        assert!(C_API_ERROR_SHORT_MESSAGE.len() <= MAX_SHORT_MESSAGE_LEN);
        assert!(PANIC_SHORT_MESSAGE.len() <= MAX_SHORT_MESSAGE_LEN);
    }

    /// Both places get the error: the short message in the struct, the long one, with the
    /// details, as the last error.
    #[test]
    fn both_messages_are_reported() {
        let mut error = new_error();
        let malformed = InstanceCreationError::Malformed(ForeignMessage::new("unexpected end"));
        let code = report_error(&mut error, malformed);
        assert_eq!(code, 204);
        assert_eq!(
            short_message(&error),
            "could not create wasmer instance: malformed code"
        );
        assert_eq!(
            get_last_error_string(),
            "could not create wasmer instance: malformed code: unexpected end"
        );
    }

    #[test]
    fn c_api_errors_and_a_null_error_pointer() {
        let mut error = new_error();
        assert_eq!(
            report_c_api_error(&mut error, "instance ptr is null"),
            crate::VM_EXEC_ERROR
        );
        assert_eq!(short_message(&error), C_API_ERROR_SHORT_MESSAGE);
        assert_eq!(get_last_error_string(), "instance ptr is null");
        // no struct: the last error only
        assert_eq!(
            report_c_api_error(std::ptr::null_mut(), "no struct"),
            crate::VM_EXEC_ERROR
        );
        assert_eq!(get_last_error_string(), "no struct");
    }
}
