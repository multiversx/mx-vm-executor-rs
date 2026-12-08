use std::slice;

use crate::capi_error::vm_exec_error_t;
use meta::capi_safe_unwind;
use multiversx_chain_vm_executor::CacheArtifact;

use crate::{
    capi_compilation_options::vm_exec_compilation_options_t,
    capi_executor::{CapiExecutor, vm_exec_executor_t},
    capi_instance::{CapiInstance, vm_exec_instance_t},
    vm_exec_result_t,
};

/// Caches an instance.
///
/// # Safety
///
/// C API function, works with raw object pointers.
#[allow(clippy::cast_ptr_alignment)]
#[unsafe(no_mangle)]
#[capi_safe_unwind(crate::VM_EXEC_PANIC, error)]
pub unsafe extern "C" fn vm_exec_instance_cache(
    instance_ptr: *const vm_exec_instance_t,
    cache_bytes_ptr: *mut *const u8,
    cache_bytes_len: *mut u32,
    error: *mut vm_exec_error_t,
) -> vm_exec_result_t {
    let capi_instance =
        cast_input_const_ptr!(error; instance_ptr, CapiInstance, "instance ptr is null");

    let result = capi_instance.content.cache();
    match result {
        Ok(cache_artifact) => {
            // handed to the caller as plain bytes, which it passes back to
            // `vm_exec_instance_from_cache`
            let bytes = cache_artifact.into_vec();
            unsafe {
                *cache_bytes_ptr = bytes.as_ptr();
                *cache_bytes_len = bytes.len() as u32;
            }
            std::mem::forget(bytes);
            crate::VM_EXEC_OK
        }
        Err(message) => crate::capi_error::report_error(error, message),
    }
}

/// Creates a new VM executor instance from cache.
///
/// All of the context comes from the provided VM executor.
///
/// # Safety
///
/// C API function, works with raw object pointers.
#[allow(clippy::cast_ptr_alignment, unused_variables)]
#[unsafe(no_mangle)]
#[capi_safe_unwind(crate::VM_EXEC_PANIC, error)]
pub unsafe extern "C" fn vm_exec_instance_from_cache(
    executor_ptr: *mut vm_exec_executor_t,
    instance_ptr_ptr: *mut *mut vm_exec_instance_t,
    cache_bytes_ptr: *mut u8,
    cache_bytes_len: u32,
    options_ptr: *const vm_exec_compilation_options_t,
    error: *mut vm_exec_error_t,
) -> vm_exec_result_t {
    let capi_executor = cast_input_ptr!(error; executor_ptr, CapiExecutor, "executor ptr is null");

    return_if_ptr_null!(error; options_ptr, "compilation options ptr is null");

    // as in `vm_exec_new_instance`: empty bytes may come without a pointer, and the executor
    // refuses them itself
    let cache_bytes: &[u8] = if cache_bytes_len == 0 {
        &[]
    } else {
        if cache_bytes_ptr.is_null() {
            return crate::capi_error::report_c_api_error(error, "cache bytes ptr is null");
        }

        unsafe { slice::from_raw_parts(cache_bytes_ptr, cache_bytes_len as usize) }
    };
    // SAFETY: the caller (the Go VM) passes back only bytes it got from `vm_exec_instance_cache`,
    // from its own compiled-code cache.
    let cache_artifact = unsafe { CacheArtifact::from_bytes_unchecked(cache_bytes) };
    let compilation_options = unsafe { (*options_ptr).to_legacy() };
    let instance_result = capi_executor
        .content
        .new_instance_from_cache(cache_artifact, &compilation_options);
    match instance_result {
        Ok(instance_box) => {
            let capi_instance = CapiInstance {
                content: instance_box,
            };
            unsafe {
                *instance_ptr_ptr =
                    Box::into_raw(Box::new(capi_instance)) as *mut vm_exec_instance_t;
            }
            crate::VM_EXEC_OK
        }
        Err(message) => crate::capi_error::report_error(error, message),
    }
}
