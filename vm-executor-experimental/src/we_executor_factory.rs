use multiversx_chain_vm_executor::{
    Executor, ExecutorFactory, ExecutorFactoryArgs, ExecutorInitError,
};

use crate::ExperimentalExecutor;

/// Produces the Wasmer 7 backend.
#[derive(Debug, Default, Clone, Copy)]
pub struct ExperimentalExecutorFactory;

impl ExecutorFactory for ExperimentalExecutorFactory {
    fn new_executor(
        &self,
        args: ExecutorFactoryArgs,
    ) -> Result<Box<dyn Executor>, ExecutorInitError> {
        Ok(Box::new(
            ExperimentalExecutor::new(args.runtime).with_opcode_trace(args.opcode_trace),
        ))
    }

    fn backend_name(&self) -> &'static str {
        "wasmer7"
    }
}
