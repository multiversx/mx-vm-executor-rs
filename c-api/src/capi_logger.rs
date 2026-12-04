use std::sync::Once;

use crate::{set_log_level, u64_to_log_level};
use meta::capi_safe_unwind;

#[cfg(test)]
use crate::service_singleton::with_service;
use crate::{
    basic_types::vm_exec_result_t,
    capi_error::{report_c_api_error, vm_exec_error_t},
};

static PANIC_HANDLER: Once = Once::new();

pub fn set_panic_handler() {
    // Initialize the panic handler only once
    PANIC_HANDLER.call_once(|| {
        std::panic::set_hook(Box::new(|_| {}));
    });
}

/// The text of a panic contained at the C API boundary (see `capi_safe_unwind`).
pub fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic".to_string())
}

/// Sets the log level.
///
/// # Safety
///
/// C API function, works with raw object pointers.
#[unsafe(no_mangle)]
#[capi_safe_unwind(crate::VM_EXEC_PANIC, error)]
pub unsafe extern "C" fn vm_exec_set_log_level(
    value: u64,
    error: *mut vm_exec_error_t,
) -> vm_exec_result_t {
    let result = u64_to_log_level(value);

    match result {
        Ok(level) => {
            set_log_level(level);
            crate::VM_EXEC_OK
        }
        Err(message) => report_c_api_error(error, message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capi_error::{
        get_last_error_string,
        tests::{new_error, short_message},
    };

    #[capi_safe_unwind(-1, error)]
    fn panics(text: &str, error: *mut vm_exec_error_t) -> i32 {
        if text.is_empty() {
            0
        } else {
            panic!("{}", text)
        }
    }

    #[capi_safe_unwind(-1)]
    fn panics_without_error(text: &str) -> i32 {
        if text.is_empty() {
            0
        } else {
            panic!("{}", text)
        }
    }

    #[test]
    fn contained_panic_writes_both_places() {
        let mut error = new_error();
        assert_eq!(panics("boom", &mut error), -1);
        assert_eq!(get_last_error_string(), "panic: boom");
        assert_eq!(
            short_message(&error),
            crate::capi_error::PANIC_SHORT_MESSAGE
        );

        assert_eq!(panics_without_error("bang"), -1);
        assert_eq!(get_last_error_string(), "panic: bang");
    }

    #[test]
    fn no_panic_leaves_the_errors_alone() {
        with_service(|service| service.update_last_error_str("kept".to_string()));
        let mut error = new_error();
        assert_eq!(panics("", &mut error), 0);
        assert_eq!(get_last_error_string(), "kept");
        assert_eq!(short_message(&error), "");
    }
}
