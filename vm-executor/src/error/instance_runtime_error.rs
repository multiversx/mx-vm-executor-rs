use std::fmt::{self, Display, Formatter};

use super::{
    CodedError, ErrorCode, ForeignMessage, GlobalAccessError, MemoryError, PREFIX_INSTANCE_RUNTIME,
    ShortMessage, write_long,
};

/// Everything done with an instance once it exists (the methods of `InstanceLegacy`, and of
/// `Instance` and `InstanceState`): calls, gas, breakpoints and memory. Reset and caching have
/// their own
/// [`InstanceResetError`](super::InstanceResetError) and [`InstanceCacheError`](super::InstanceCacheError).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstanceRuntimeError {
    // ---------------------------------------------------------------------------------------------
    // Calls
    // ---------------------------------------------------------------------------------------------
    /// The instance has no exported function of that name.
    FunctionNotFound,

    /// The call trapped, or a hook failed, other than through a breakpoint. The details are the
    /// `Display` of Wasmer's `RuntimeError`: `RuntimeError: {message}`, then one line per wasm
    /// frame, `    at {function name} ({module name}[{function index}]:0x{offset})`. The message
    /// is a trap code's text, or `Wasmer VM out of memory`, or a host error.
    CallFailed(ForeignMessage),

    // ---------------------------------------------------------------------------------------------
    // Instance globals and memory
    // ---------------------------------------------------------------------------------------------
    /// Reading or writing a global of the middlewares, or getting the memory.
    Global(GlobalAccessError),

    /// Resetting the stack counter, at the start of a call.
    StackCounterReset(GlobalAccessError),

    /// The breakpoint global holds a value that is not a `BreakpointValueLegacy`.
    UnknownBreakpointValue,

    /// The memory could not grow. The details are Wasmer's `MemoryError`, e.g. `The memory could
    /// not grow: current size {} pages, requested increase: {} pages`.
    MemoryGrow(ForeignMessage),

    /// A hook asked for a range outside the instance memory. Only the new traits: the checks of [`crate::checked_load_range`] and
    /// the functions next to it, which every backend shares.
    Memory(MemoryError),

    // ---------------------------------------------------------------------------------------------
    // The new traits
    // ---------------------------------------------------------------------------------------------
    /// A hook reached for its instance after the instance had been dropped. The hooks hold only a weak reference, so that the instance and its imports do
    /// not keep each other alive.
    InstanceDropped,

    /// The default of `InstanceState::handle_early_exit_legacy`, for a backend that does not stop
    /// on an early exit through the breakpoint global.
    EarlyExitNotSupported,
}

impl Display for InstanceRuntimeError {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        use InstanceRuntimeError::*;
        let details = match self {
            CallFailed(message) | MemoryGrow(message) => Some(message.0.clone()),
            Global(error) | StackCounterReset(error) => error.details(),
            FunctionNotFound
            | UnknownBreakpointValue
            | Memory(_)
            | InstanceDropped
            | EarlyExitNotSupported => None,
        };
        write_long(f, self.short_message(), details)
    }
}

impl std::error::Error for InstanceRuntimeError {}

impl CodedError for InstanceRuntimeError {
    fn code(&self) -> ErrorCode {
        use InstanceRuntimeError::*;
        match self {
            FunctionNotFound => ErrorCode::FunctionNotFound,
            CallFailed(_) => ErrorCode::CallFailed,
            UnknownBreakpointValue => ErrorCode::UnknownBreakpointValue,
            MemoryGrow(_) => ErrorCode::MemoryGrow,
            Memory(error) => error.runtime_code(),
            InstanceDropped => ErrorCode::InstanceDropped,
            EarlyExitNotSupported => ErrorCode::EarlyExitNotSupported,
            Global(error) => error.runtime_code(),
            StackCounterReset(error) => error.stack_counter_code(),
        }
    }

    fn short_message(&self) -> ShortMessage {
        use InstanceRuntimeError::*;
        let reason = match self {
            FunctionNotFound => "function not found",
            CallFailed(_) => "call failed",
            UnknownBreakpointValue => "unknown breakpoint",
            MemoryGrow(_) => "memory grow failed",
            Memory(error) => error.reason(),
            InstanceDropped => "instance dropped",
            EarlyExitNotSupported => "early exit not supported",
            Global(error) => error.reason(),
            StackCounterReset(error) => error.stack_counter_reason(),
        };
        ShortMessage {
            prefix: PREFIX_INSTANCE_RUNTIME,
            reason,
        }
    }
}

impl From<GlobalAccessError> for InstanceRuntimeError {
    fn from(error: GlobalAccessError) -> Self {
        InstanceRuntimeError::Global(error)
    }
}

impl From<MemoryError> for InstanceRuntimeError {
    fn from(error: MemoryError) -> Self {
        InstanceRuntimeError::Memory(error)
    }
}
