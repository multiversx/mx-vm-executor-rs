/// Returns early if the pointer is null:
///
/// * `return_if_ptr_null!(error; ptr, message)`, in a function that returns a `vm_exec_result_t`:
///   reports the message in its `*mut vm_exec_error_t` argument, and returns `VM_EXEC_ERROR`;
/// * `return_if_ptr_null!(ptr, message, value)`, in a function without an error argument: returns
///   `value`.
macro_rules! return_if_ptr_null {
    ($error:ident; $ptr_var:ident, $err_msg:expr) => {
        if $ptr_var.is_null() {
            return crate::capi_error::report_c_api_error($error, $err_msg);
        }
    };
    ($ptr_var:ident, $err_msg:expr, $err_return_val:expr) => {
        if $ptr_var.is_null() {
            let _ = $err_msg;
            return $err_return_val;
        }
    };
}

/// Casts a pointer to a mutable reference, returning early if it is null, as
/// `return_if_ptr_null`.
macro_rules! cast_input_ptr {
    ($error:ident; $ptr_var:ident, $expected_ty:ty, $err_msg:expr) => {
        if $ptr_var.is_null() {
            return crate::capi_error::report_c_api_error($error, $err_msg);
        } else {
            unsafe { &mut *($ptr_var as *mut $expected_ty) }
        }
    };
    ($ptr_var:ident, $expected_ty:ty, $err_msg:expr, $err_return_val:expr) => {
        if $ptr_var.is_null() {
            let _ = $err_msg;
            return $err_return_val;
        } else {
            unsafe { &mut *($ptr_var as *mut $expected_ty) }
        }
    };
}

/// Casts a pointer to a shared reference, returning early if it is null, as
/// `return_if_ptr_null`.
#[allow(unused_macros)]
macro_rules! cast_input_const_ptr {
    ($error:ident; $ptr_var:ident, $expected_ty:ty, $err_msg:expr) => {
        if $ptr_var.is_null() {
            return crate::capi_error::report_c_api_error($error, $err_msg);
        } else {
            unsafe { &*($ptr_var as *const $expected_ty) }
        }
    };
    ($ptr_var:ident, $expected_ty:ty, $err_msg:expr, $err_return_val:expr) => {
        if $ptr_var.is_null() {
            let _ = $err_msg;
            return $err_return_val;
        } else {
            unsafe { &*($ptr_var as *const $expected_ty) }
        }
    };
}
