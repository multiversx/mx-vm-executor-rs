use crate::executor_interface::{
    Executor, ExecutorFactory, ExecutorFactoryArgs, ExecutorInitError,
};

use super::WasmerProdExecutor;

/// Produces the Wasmer 2.2 backend, through the new traits.
#[derive(Debug, Default, Clone, Copy)]
pub struct WasmerProdExecutorFactory;

impl ExecutorFactory for WasmerProdExecutorFactory {
    fn new_executor(
        &self,
        args: ExecutorFactoryArgs,
    ) -> Result<Box<dyn Executor>, ExecutorInitError> {
        Ok(Box::new(
            WasmerProdExecutor::new(args.runtime).with_opcode_trace(args.opcode_trace),
        ))
    }

    fn backend_name(&self) -> &'static str {
        "wasmer2"
    }
}
