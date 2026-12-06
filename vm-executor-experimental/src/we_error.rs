use thiserror::Error;

/// The errors of the Wasmer 7 backend.
#[derive(Error, Debug)]
pub enum ExperimentalError {
    /// One of the middlewares' globals, named in the first field, could not be found among the
    /// instance's exports.
    #[error("{0} global access error: {1}")]
    GlobalAccess(&'static str, wasmer::ExportError),

    /// Writing the named global failed.
    #[error("{0} set global value error")]
    SetGlobalValue(&'static str, wasmer::RuntimeError),

    /// The named global does not hold the type the middleware gave it.
    #[error("{0} error parsing global value: {1}")]
    ParseGlobalValue(&'static str, &'static str),

    /// A hook reached for its instance after the instance had been dropped. The hook's state
    /// holds only a `Weak`, so that the instance and its import object do not keep each other
    /// alive.
    #[error("uninitialized wasmer_inner weak pointer")]
    BadInstanceInnerPointer,

    /// The breakpoint global held a value that is not a breakpoint.
    #[error("error decoding breakpoint value: {0}")]
    UnknownBreakpointValue(u64),

    /// The call failed, and neither an early exit, a stop request nor a breakpoint explains
    /// it: a trap.
    #[error("instance call error: {0}")]
    InstanceCall(wasmer::RuntimeError),

    /// The instance's memory could not be reached.
    #[error("instance memory access error: {0}")]
    MemoryAccess(String),

    /// An empty cache artifact was passed to `new_instance_from_cache`: no instance has ever
    /// serialized to nothing, so this is a host bug, caught before it reaches the deserializer.
    #[error("cache artifact is empty")]
    EmptyCacheArtifact,
}
