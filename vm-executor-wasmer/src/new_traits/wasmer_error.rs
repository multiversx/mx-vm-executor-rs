use crate::executor_interface::{InstanceCacheError, InstanceResetError, InstanceRuntimeError};
use thiserror::Error;

/// The errors of the Wasmer 2.2 new-traits adapter.
///
/// Mostly wrappers: the adapter calls into the legacy instance, whose errors are already
/// typed, and records which operation it was doing.
#[derive(Error, Debug)]
pub enum WasmerExecutorError {
    /// A hook reached for its instance after the instance had been dropped. The hook's state
    /// holds only a `Weak`, so that the instance and its import object do not keep each other
    /// alive.
    #[error("bad wasmer instance pointer")]
    BadInstancePointer,

    /// Reading the points used, from inside a hook.
    #[error("get points used error: {0}")]
    GetPointsUsed(InstanceRuntimeError),

    /// Writing the points used, from inside a hook.
    #[error("set points used error: {0}")]
    SetPointsUsed(InstanceRuntimeError),

    /// Applying the call's points limit, before the call ran.
    #[error("set points limit error: {0}")]
    SetPointsLimit(InstanceRuntimeError),

    /// The call failed, and neither an early exit nor a breakpoint explains it: a trap, or the
    /// breakpoint could not be read.
    #[error("instance call error: {0}")]
    InstanceCall(InstanceRuntimeError),

    /// Any other operation on the legacy instance: the points counter between calls, memory.
    #[error("instance call error: {0}")]
    WrappedInstance(InstanceRuntimeError),

    /// [`Instance::reset`](crate::executor_interface::Instance::reset) failed.
    #[error("instance call error: {0}")]
    WrappedInstanceReset(InstanceResetError),

    /// [`Instance::cache`](crate::executor_interface::Instance::cache) failed.
    #[error("instance call error: {0}")]
    WrappedInstanceCache(InstanceCacheError),

    /// An empty cache artifact was passed to `new_instance_from_cache`: no instance has ever
    /// serialized to nothing, so this is a host bug, caught before it reaches the deserializer.
    #[error("cache artifact is empty")]
    EmptyCacheArtifact,
}
