use libc::{c_char, c_int};
use std::{ptr, slice};

/// The result of a C API function: [`VM_EXEC_OK`], or the code of the error.
///
/// The codes of the errors of the executor are those of `multiversx_chain_vm_executor::ErrorCode`
/// (see the `error_code` module of `vm-executor`): one per error, grouped by operation (1xx to
/// 7xx). The short message of the error is in the `vm_exec_error_t` that the caller passes, the
/// legacy one is the last error (see `capi_error`).
#[allow(non_camel_case_types)]
pub type vm_exec_result_t = u32;

/// Success.
pub const VM_EXEC_OK: vm_exec_result_t = 1;

/// An error of the C API itself: a null pointer, an argument that cannot be converted.
pub const VM_EXEC_ERROR: vm_exec_result_t = 2;

/// A panic, contained at the C API boundary.
pub const VM_EXEC_PANIC: vm_exec_result_t = 3;

#[allow(non_camel_case_types)]
#[repr(C)]
pub struct vm_exec_byte_array {
    pub bytes: *const u8,
    pub bytes_len: u32,
}

impl vm_exec_byte_array {
    /// Get the data as a slice
    pub fn as_slice<'a>(&self) -> &'a [u8] {
        unsafe { get_slice_checked(self.bytes, self.bytes_len as usize) }
    }
}

/// Gets a slice from a pointer and a length, returning an empty slice if the
/// pointer is null
#[inline]
pub(crate) unsafe fn get_slice_checked<'a, T>(ptr: *const T, len: usize) -> &'a [T] {
    if ptr.is_null() {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(ptr, len) }
    }
}

pub(crate) fn string_length(s: String) -> c_int {
    if s.is_empty() {
        0
    } else {
        s.len() as c_int + 1 // NULL terminator
    }
}

/// Copies a String to destination pointer, over the C API.
pub(crate) unsafe fn string_copy(
    s: String,
    dest_buffer: *mut c_char,
    dest_buffer_len: c_int,
) -> c_int {
    unsafe {
        if dest_buffer.is_null() {
            // buffer pointer is null
            return -1;
        }

        let dest_buffer_len = dest_buffer_len as usize;

        if s.len() >= dest_buffer_len {
            // buffer is too small to hold the error message
            return -1;
        }

        let dest_buffer = slice::from_raw_parts_mut(dest_buffer as *mut u8, dest_buffer_len);

        ptr::copy_nonoverlapping(s.as_ptr(), dest_buffer.as_mut_ptr(), s.len());

        // Add a trailing null so people using the string as a `char *` don't
        // accidentally read into garbage.
        dest_buffer[s.len()] = 0;

        s.len() as c_int + 1
    }
}

#[allow(non_camel_case_types)]
#[repr(C)]
pub struct vm_exec_byte_array_list {
    pub arrays: *const vm_exec_byte_array,
    pub arrays_len: u32,
}
