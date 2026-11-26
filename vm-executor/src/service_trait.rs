use crate::{ExecutorInitError, ExecutorLegacy, VMHooksLegacy};

pub type ExecutorError = Box<dyn std::error::Error>;

pub trait ExecutorLastError {
    /// Updates the last known error.
    fn update_last_error_str(&mut self, err_str: String);

    /// Returns the last known error.
    fn get_last_error_string(&self) -> String;

    /// Updates the last known error of the executor: its message, and its short message (see
    /// `CodedError::short_message`).
    fn update_last_error(&mut self, message: String, short_message: String) {
        let _ = short_message;
        self.update_last_error_str(message);
    }

    /// Returns the short message of the last known error, empty if it has none (an error of the
    /// C API itself, or a panic).
    fn get_last_error_short_string(&self) -> String {
        String::new()
    }
}

pub trait ExecutorService: ExecutorLastError {
    /// Creates a new VM executor.
    fn new_executor(
        &self,
        vm_hooks_builder: Box<dyn VMHooksLegacy>,
    ) -> Result<Box<dyn ExecutorLegacy>, ExecutorInitError>;
}
