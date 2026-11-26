use crate::executor_interface::{
    ExecutorInitError, ExecutorLastError, ExecutorLegacy, ExecutorService, VMHooksLegacy,
};
use log::trace;

use crate::WasmerExecutor;

#[derive(Default)]
pub struct BasicExecutorService {
    pub last_error: String,
    pub last_error_short: String,
}

impl BasicExecutorService {
    pub fn new() -> Self {
        Self {
            last_error: String::new(),
            last_error_short: String::new(),
        }
    }
}

impl ExecutorLastError for BasicExecutorService {
    fn update_last_error_str(&mut self, err_str: String) {
        self.last_error = err_str;
        self.last_error_short.clear();
    }

    fn get_last_error_string(&self) -> String {
        self.last_error.clone()
    }

    fn update_last_error(&mut self, message: String, short_message: String) {
        self.last_error = message;
        self.last_error_short = short_message;
    }

    fn get_last_error_short_string(&self) -> String {
        self.last_error_short.clone()
    }
}

impl ExecutorService for BasicExecutorService {
    fn new_executor(
        &self,
        vm_hooks_builder: Box<dyn VMHooksLegacy>,
    ) -> Result<Box<dyn ExecutorLegacy>, ExecutorInitError> {
        trace!("Initializing WasmerExecutor ...");
        Ok(Box::new(WasmerExecutor::new(vm_hooks_builder)))
    }
}
