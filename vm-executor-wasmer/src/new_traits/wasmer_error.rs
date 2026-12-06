use crate::executor_interface::{InstanceCacheError, InstanceResetError, InstanceRuntimeError};
use thiserror::Error;

#[derive(Error, Debug)]
pub enum WasmerExecutorError {
    #[error("bad wasmer instance pointer")]
    BadInstancePointer,

    #[error("get points used error: {0}")]
    GetPointsUsed(InstanceRuntimeError),

    #[error("set points used error: {0}")]
    SetPointsUsed(InstanceRuntimeError),

    #[error("set points limit error: {0}")]
    SetPointsLimit(InstanceRuntimeError),

    #[error("instance call error: {0}")]
    InstanceCall(InstanceRuntimeError),

    #[error("instance call error: {0}")]
    WrappedInstance(InstanceRuntimeError),

    #[error("instance call error: {0}")]
    WrappedInstanceReset(InstanceResetError),

    #[error("instance call error: {0}")]
    WrappedInstanceCache(InstanceCacheError),

    #[error("cache artifact is empty")]
    EmptyCacheArtifact,
}
