use crate::capi_error::vm_exec_error_t;
use crate::capi_executor::{CapiExecutor, vm_exec_executor_t};
use crate::capi_instance::{CapiInstance, vm_exec_instance_t};
use crate::capi_instance_config::vm_exec_instance_config_t;
use crate::vm_exec_result_t;
use meta::capi_safe_unwind;

/// Sets the instance configuration (opcode version, opcode costs, start
/// function policy) for the given executor. It applies to every instance
/// created afterwards, from bytecode or from cache.
///
/// This function returns `VM_EXEC_OK` upon success, the code of the error otherwise,
/// with its short message in `error`, and its legacy message as the last error (see `capi_error`).
///
/// # Safety
///
/// C API function, works with raw object pointers.
#[allow(clippy::cast_ptr_alignment)]
#[unsafe(no_mangle)]
#[capi_safe_unwind(crate::VM_EXEC_PANIC, error)]
pub unsafe extern "C" fn vm_exec_set_instance_config(
    executor_ptr: *mut vm_exec_executor_t,
    instance_config_ptr: *const vm_exec_instance_config_t,
    error: *mut vm_exec_error_t,
) -> vm_exec_result_t {
    let capi_executor = cast_input_ptr!(error; executor_ptr, CapiExecutor, "executor ptr is null");
    return_if_ptr_null!(error; instance_config_ptr, "instance config ptr is null");

    let instance_config = match unsafe { (*instance_config_ptr).to_instance_config() } {
        Ok(instance_config) => instance_config,
        Err(message) => return crate::capi_error::report_c_api_error(error, &message),
    };

    let result = capi_executor.content.set_instance_config(instance_config);
    match result {
        Ok(()) => crate::VM_EXEC_OK,
        Err(message) => crate::capi_error::report_error(error, message),
    }
}

/// Sets the number of points(gas) limit for the given instance.
///
/// This function returns `VM_EXEC_OK` upon success, the code of the error otherwise,
/// with its short message in `error`, and its legacy message as the last error (see `capi_error`).
///
/// # Safety
///
/// C API function, works with raw object pointers.
#[allow(clippy::cast_ptr_alignment)]
#[unsafe(no_mangle)]
#[capi_safe_unwind(crate::VM_EXEC_PANIC, error)]
pub unsafe extern "C" fn vm_exec_instance_set_points_limit(
    instance_ptr: *const vm_exec_instance_t,
    limit: u64,
    error: *mut vm_exec_error_t,
) -> vm_exec_result_t {
    let capi_instance =
        cast_input_const_ptr!(error; instance_ptr, CapiInstance, "instance ptr is null");
    let result = capi_instance.content.set_points_limit(limit);
    match result {
        Ok(()) => crate::VM_EXEC_OK,
        Err(message) => crate::capi_error::report_error(error, message),
    }
}

/// Sets the number of points(gas) for the given instance.
///
/// This function returns `VM_EXEC_OK` upon success, the code of the error otherwise,
/// with its short message in `error`, and its legacy message as the last error (see `capi_error`).
///
/// # Safety
///
/// C API function, works with raw object pointers.
#[allow(clippy::cast_ptr_alignment)]
#[unsafe(no_mangle)]
#[capi_safe_unwind(crate::VM_EXEC_PANIC, error)]
pub unsafe extern "C" fn vm_exec_instance_set_points_used(
    instance_ptr: *const vm_exec_instance_t,
    points: u64,
    error: *mut vm_exec_error_t,
) -> vm_exec_result_t {
    let capi_instance =
        cast_input_const_ptr!(error; instance_ptr, CapiInstance, "instance ptr is null");
    let result = capi_instance.content.set_points_used(points);
    match result {
        Ok(()) => crate::VM_EXEC_OK,
        Err(message) => crate::capi_error::report_error(error, message),
    }
}

/// Returns the number of points(gas) used by the given instance.
///
/// # Safety
///
/// C API function, works with raw object pointers.
#[allow(clippy::cast_ptr_alignment)]
#[unsafe(no_mangle)]
#[capi_safe_unwind(0)]
pub unsafe extern "C" fn vm_exec_instance_get_points_used(
    instance_ptr: *const vm_exec_instance_t,
) -> u64 {
    let capi_instance =
        cast_input_const_ptr!(instance_ptr, CapiInstance, "instance ptr is null", 0);
    let result = capi_instance.content.get_points_used();
    // a failure has no error argument to go to: it reads as 0
    result.unwrap_or_default()
}
