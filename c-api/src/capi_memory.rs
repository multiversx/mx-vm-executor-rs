//! Instantiate a module, call functions, and read exports.

use crate::capi_error::vm_exec_error_t;
use meta::capi_safe_unwind;

use crate::{
    capi_instance::{CapiInstance, vm_exec_instance_t},
    vm_exec_result_t,
};
use std::ptr;

/// Gets the size in bytes of the memory data.
///
/// This function returns 0 if `memory` is a null pointer.
///
/// # Safety
///
/// C API function, works with raw object pointers.
#[allow(clippy::cast_ptr_alignment)]
#[unsafe(no_mangle)]
#[capi_safe_unwind(0)]
pub unsafe extern "C" fn vm_exec_instance_memory_data_length(
    instance_ptr: *mut vm_exec_instance_t,
) -> u64 {
    let capi_instance = cast_input_ptr!(instance_ptr, CapiInstance, "instance ptr is null", 0);
    let result = capi_instance.content.memory_length();
    // a failure has no error argument to go to: it reads as 0
    result.unwrap_or_default()
}

/// Gets a pointer to the beginning of the contiguous memory data
/// bytes.
///
/// The function returns `NULL` if `memory` is a null pointer.
///
/// Note that when the memory grows, it can be reallocated, and thus
/// the returned pointer can be invalidated.
///
/// # Safety
///
/// C API function, works with raw object pointers.
#[allow(clippy::cast_ptr_alignment)]
#[unsafe(no_mangle)]
#[capi_safe_unwind(ptr::null_mut())]
pub unsafe extern "C" fn vm_exec_instance_memory_data(
    instance_ptr: *mut vm_exec_instance_t,
) -> *mut u8 {
    let capi_instance = cast_input_ptr!(
        instance_ptr,
        CapiInstance,
        "instance ptr is null",
        ptr::null_mut()
    );
    let result = capi_instance.content.memory_ptr();
    match result {
        Ok(data) => data,
        Err(_) => ptr::null_mut(),
    }
}

/// Grows a memory by the given number of pages (of 65Kb each).
///
/// The functions return `VM_EXEC_OK` upon success, the code of the error otherwise,
/// with its short message in `error`, and its legacy message as the last error (see `capi_error`).
///
/// # Safety
///
/// C API function, works with raw object pointers.
#[allow(clippy::cast_ptr_alignment)]
#[unsafe(no_mangle)]
#[capi_safe_unwind(crate::VM_EXEC_PANIC, error)]
pub unsafe extern "C" fn vm_exec_instance_memory_grow(
    instance_ptr: *mut vm_exec_instance_t,
    by_num_pages: u32,
    error: *mut vm_exec_error_t,
) -> vm_exec_result_t {
    let capi_instance = cast_input_ptr!(error; instance_ptr, CapiInstance, "instance ptr is null");
    let grow_result = capi_instance.content.memory_grow(by_num_pages);

    match grow_result {
        Ok(_) => crate::VM_EXEC_OK,
        Err(grow_error) => crate::capi_error::report_error(error, grow_error),
    }
}
