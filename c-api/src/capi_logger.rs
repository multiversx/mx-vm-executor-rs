use std::sync::Once;

use crate::{set_log_level, u64_to_log_level};
use meta::capi_safe_unwind;

use crate::{basic_types::vm_exec_result_t, service_singleton::with_service};

static PANIC_HANDLER: Once = Once::new();

pub fn set_panic_handler() {
    // Initialize the panic handler only once
    PANIC_HANDLER.call_once(|| {
        std::panic::set_hook(Box::new(|_| {}));
    });
}

/// Called when a panic was contained at the C API boundary (see `capi_safe_unwind`): saves its
/// message as the last error. The last error is thread-local and is read by the caller after a
/// failure, so without this it would read a stale message left by an earlier failure on the same
/// thread, or none.
pub fn record_panic(payload: Box<dyn std::any::Any + Send>) {
    let message = payload
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic".to_string());
    with_service(|service| service.update_last_error_str(format!("panic: {message}")));
}

/// Sets the log level.
#[unsafe(no_mangle)]
#[capi_safe_unwind(vm_exec_result_t::VM_EXEC_ERROR)]
pub extern "C" fn vm_exec_set_log_level(value: u64) -> vm_exec_result_t {
    let result = u64_to_log_level(value);

    match result {
        Ok(level) => {
            set_log_level(level);
            vm_exec_result_t::VM_EXEC_OK
        }
        Err(message) => {
            with_service(|service| service.update_last_error_str(message.to_string()));
            vm_exec_result_t::VM_EXEC_ERROR
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[capi_safe_unwind(-1)]
    fn panics(message: &str) -> i32 {
        if message.is_empty() {
            0
        } else {
            panic!("{}", message)
        }
    }

    #[test]
    fn contained_panic_sets_the_last_error() {
        with_service(|service| service.update_last_error_str("stale error".to_string()));
        assert_eq!(panics("boom"), -1);
        let last_error = with_service(|service| service.get_last_error_string());
        assert_eq!(last_error, "panic: boom");
    }

    #[test]
    fn no_panic_leaves_the_last_error_alone() {
        with_service(|service| service.update_last_error_str("kept".to_string()));
        assert_eq!(panics(""), 0);
        let last_error = with_service(|service| service.get_last_error_string());
        assert_eq!(last_error, "kept");
    }
}
