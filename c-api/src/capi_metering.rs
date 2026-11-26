use crate::capi_executor::{CapiExecutor, vm_exec_executor_t};
use crate::capi_instance::{CapiInstance, vm_exec_instance_t};
use crate::capi_instance_config::vm_exec_instance_config_t;
use crate::service_singleton::with_service;
use crate::vm_exec_result_t;
use meta::capi_safe_unwind;

/// Sets the instance configuration (opcode version, opcode costs, start
/// function policy) for the given executor. It applies to every instance
/// created afterwards, from bytecode or from cache.
///
/// This function returns `vm_exec_result_t::WASMER_OK` upon success,
/// `vm_exec_result_t::WASMER_ERROR` otherwise. You can use
/// `wasmer_last_error_message()` to get the generated error message.
///
/// # Safety
///
/// C API function, works with raw object pointers.
#[allow(clippy::cast_ptr_alignment)]
#[unsafe(no_mangle)]
#[capi_safe_unwind(vm_exec_result_t::VM_EXEC_ERROR)]
pub unsafe extern "C" fn vm_exec_set_instance_config(
    executor_ptr: *mut vm_exec_executor_t,
    instance_config_ptr: *const vm_exec_instance_config_t,
) -> vm_exec_result_t {
    let capi_executor = cast_input_ptr!(executor_ptr, CapiExecutor, "executor ptr is null");
    return_if_ptr_null!(instance_config_ptr, "instance config ptr is null");

    let instance_config = match unsafe { (*instance_config_ptr).to_instance_config() } {
        Ok(instance_config) => instance_config,
        Err(message) => {
            with_service(|service| service.update_last_error_str(message));
            return vm_exec_result_t::VM_EXEC_ERROR;
        }
    };

    let result = capi_executor.content.set_instance_config(instance_config);
    match result {
        Ok(()) => vm_exec_result_t::VM_EXEC_OK,
        Err(message) => {
            with_service(|service| service.update_last_error_str(message.to_string()));
            vm_exec_result_t::VM_EXEC_ERROR
        }
    }
}

/// Sets the number of points(gas) limit for the given instance.
///
/// This function returns `vm_exec_result_t::WASMER_OK` upon success,
/// `vm_exec_result_t::WASMER_ERROR` otherwise. You can use
/// `wasmer_last_error_message()` to get the generated error message.
///
/// # Safety
///
/// C API function, works with raw object pointers.
#[allow(clippy::cast_ptr_alignment)]
#[unsafe(no_mangle)]
#[capi_safe_unwind(vm_exec_result_t::VM_EXEC_ERROR)]
pub unsafe extern "C" fn vm_exec_instance_set_points_limit(
    instance_ptr: *const vm_exec_instance_t,
    limit: u64,
) -> vm_exec_result_t {
    let capi_instance = cast_input_const_ptr!(instance_ptr, CapiInstance, "instance ptr is null");
    let result = capi_instance.content.set_points_limit(limit);
    match result {
        Ok(()) => vm_exec_result_t::VM_EXEC_OK,
        Err(message) => {
            with_service(|service| service.update_last_error_str(message.to_string()));
            vm_exec_result_t::VM_EXEC_ERROR
        }
    }
}

/// Sets the number of points(gas) for the given instance.
///
/// This function returns `vm_exec_result_t::WASMER_OK` upon success,
/// `vm_exec_result_t::WASMER_ERROR` otherwise. You can use
/// `wasmer_last_error_message()` to get the generated error message.
///
/// # Safety
///
/// C API function, works with raw object pointers.
#[allow(clippy::cast_ptr_alignment)]
#[unsafe(no_mangle)]
#[capi_safe_unwind(vm_exec_result_t::VM_EXEC_ERROR)]
pub unsafe extern "C" fn vm_exec_instance_set_points_used(
    instance_ptr: *const vm_exec_instance_t,
    points: u64,
) -> vm_exec_result_t {
    let capi_instance = cast_input_const_ptr!(instance_ptr, CapiInstance, "instance ptr is null");
    let result = capi_instance.content.set_points_used(points);
    match result {
        Ok(()) => vm_exec_result_t::VM_EXEC_OK,
        Err(message) => {
            with_service(|service| service.update_last_error_str(message.to_string()));
            vm_exec_result_t::VM_EXEC_ERROR
        }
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
    match result {
        Ok(points) => points,
        Err(message) => {
            with_service(|service| service.update_last_error_str(message.to_string()));
            0
        }
    }
}
