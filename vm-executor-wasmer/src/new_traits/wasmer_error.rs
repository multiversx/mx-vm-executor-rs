use crate::executor_interface::VMExecutorError;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum WasmerExecutorError {
    #[error("bad wasmer instance pointer")]
    BadInstancePointer,

    #[error("get points used error: {0}")]
    GetPointsUsed(VMExecutorError),

    #[error("set points used error: {0}")]
    SetPointsUsed(VMExecutorError),

    #[error("set points limit error: {0}")]
    SetPointsLimit(VMExecutorError),

    #[error("instance call error: {0}")]
    InstanceCall(VMExecutorError),

    #[error("instance call error: {0}")]
    WrappedInstance(VMExecutorError),
}
