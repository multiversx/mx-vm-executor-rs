use std::fmt::{self, Display, Formatter};

use crate::MemoryError;

use super::{
    CodedError, ErrorCode, ForeignMessage, GlobalAccessError, PREFIX_INSTANCE_RUNTIME,
    ShortMessage, format_with, write_long,
};

const EARLY_EXIT_NOT_SUPPORTED: &str =
    "early exit via breakpoint is only supported by the legacy Wasmer 2.2 backend";

/// Everything done with an instance once it exists (the methods of `InstanceLegacy`, and of
/// `Instance` and `InstanceState`): calls, gas, breakpoints and memory. Reset and caching have
/// their own
/// [`InstanceResetError`](super::InstanceResetError) and [`InstanceCacheError`](super::InstanceCacheError).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstanceRuntimeError {
    // ---------------------------------------------------------------------------------------------
    // Calls
    // ---------------------------------------------------------------------------------------------
    /// `function not found`
    FunctionNotFound,

    /// OPEN: the `Display` of Wasmer's `RuntimeError`: `RuntimeError: {message}`, then one line per
    /// wasm frame, `    at {function name} ({module name}[{function index}]:0x{offset})`.
    ///
    /// The function and module names come from the contract's name section. The message is a trap
    /// code's text, or `Wasmer VM out of memory`, or a host error. NOT guaranteed deterministic:
    /// running out of native stack (`call stack exhausted`) and out of memory depend on the node,
    /// and the frames come from the native backtrace.
    CallFailed(ForeignMessage),

    // ---------------------------------------------------------------------------------------------
    // Instance globals and memory
    // ---------------------------------------------------------------------------------------------
    /// `{error}`: reading or writing a global of the middlewares, or getting the memory.
    Global(GlobalAccessError),

    /// `stack counter cannot be reset: {error}`: at the start of a call.
    StackCounterReset(GlobalAccessError),

    /// `unknown breakpoint`: the breakpoint global holds a value that is not a
    /// `BreakpointValueLegacy`.
    UnknownBreakpointValue,

    /// OPEN: Wasmer's `MemoryError` from `memory.grow`, e.g. `The memory could not grow: current
    /// size {} pages, requested increase: {} pages`. Its `Region` variant holds the OS error of the
    /// allocation, which is NOT deterministic.
    MemoryGrow(ForeignMessage),

    /// `{error}`, the Go VM's text (`bad bounds`, ...): a hook asked for a range outside the
    /// instance memory. Only the new traits: the checks of [`crate::checked_load_range`] and
    /// the functions next to it, which every backend shares.
    Memory(MemoryError),

    // ---------------------------------------------------------------------------------------------
    // The new traits
    // ---------------------------------------------------------------------------------------------
    /// `instance was dropped`: a hook reached for its instance after the instance had been
    /// dropped. The hooks hold only a weak reference, so that the instance and its imports do
    /// not keep each other alive.
    InstanceDropped,

    /// `early exit via breakpoint is only supported by the legacy Wasmer 2.2 backend`: the
    /// default of `InstanceState::handle_early_exit_legacy`, for a backend that does not stop
    /// on an early exit through the breakpoint global.
    EarlyExitNotSupported,
}

/// The reason of the short message of a memory access error.
fn memory_reason(error: MemoryError) -> &'static str {
    match error {
        MemoryError::BadBounds => "memory bad bounds",
        MemoryError::BadBoundsLower => "memory bad bounds (lower)",
        MemoryError::BadBoundsUpper => "memory bad bounds (upper)",
        MemoryError::NegativeLength => "memory negative length",
    }
}

/// The code of a memory access error: 531-534.
fn memory_code(error: MemoryError) -> ErrorCode {
    match error {
        MemoryError::BadBounds => ErrorCode::MemoryBadBounds,
        MemoryError::BadBoundsLower => ErrorCode::MemoryBadBoundsLower,
        MemoryError::BadBoundsUpper => ErrorCode::MemoryBadBoundsUpper,
        MemoryError::NegativeLength => ErrorCode::MemoryNegativeLength,
    }
}

impl InstanceRuntimeError {
    /// Whether the text of the error is fully defined by this crate.
    pub fn is_closed(&self) -> bool {
        use InstanceRuntimeError::*;
        match self {
            CallFailed(_) | MemoryGrow(_) => false,
            Global(error) | StackCounterReset(error) => error.is_closed(),
            FunctionNotFound
            | UnknownBreakpointValue
            | Memory(_)
            | InstanceDropped
            | EarlyExitNotSupported => true,
        }
    }
}

impl InstanceRuntimeError {
    /// Writes the legacy message (see [`CodedError::legacy_message`]): frozen.
    pub(crate) fn fmt_legacy(&self, f: &mut Formatter) -> fmt::Result {
        use InstanceRuntimeError::*;
        match self {
            FunctionNotFound => f.write_str("function not found"),
            CallFailed(message) => message.fmt(f),

            Global(error) => error.fmt(f),
            StackCounterReset(error) => write!(f, "stack counter cannot be reset: {error}"),
            UnknownBreakpointValue => f.write_str("unknown breakpoint"),
            MemoryGrow(message) => message.fmt(f),
            Memory(error) => error.fmt(f),

            InstanceDropped => f.write_str("instance was dropped"),
            EarlyExitNotSupported => f.write_str(EARLY_EXIT_NOT_SUPPORTED),
        }
    }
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
            Memory(error) => memory_code(*error),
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
            Memory(error) => memory_reason(*error),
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

    fn legacy_message(&self) -> String {
        format_with(|f| self.fmt_legacy(f))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn foreign(text: &str) -> ForeignMessage {
        ForeignMessage(text.to_string())
    }

    /// Pins every message: see the module documentation of `error`.
    #[test]
    fn messages_are_the_specified_ones() {
        use InstanceRuntimeError::*;
        let cases: Vec<(InstanceRuntimeError, &str)> = vec![
            (FunctionNotFound, "function not found"),
            (
                CallFailed(foreign("RuntimeError: unreachable")),
                "RuntimeError: unreachable",
            ),
            (
                Global(GlobalAccessError::NotI64),
                "Value is not of Wasm type i64",
            ),
            (
                StackCounterReset(GlobalAccessError::Missing {
                    name: "stack_weight".to_string(),
                }),
                "stack counter cannot be reset: Missing export stack_weight",
            ),
            (UnknownBreakpointValue, "unknown breakpoint"),
            (MemoryGrow(foreign("m")), "m"),
            (Memory(MemoryError::BadBounds), "bad bounds"),
            (Memory(MemoryError::BadBoundsLower), "bad bounds (lower)"),
            (Memory(MemoryError::BadBoundsUpper), "bad bounds (upper)"),
            (Memory(MemoryError::NegativeLength), "negative length"),
            (InstanceDropped, "instance was dropped"),
            (EarlyExitNotSupported, EARLY_EXIT_NOT_SUPPORTED),
        ];
        for (error, expected) in cases {
            assert_eq!(error.legacy_message(), expected, "{error:?}");
        }
    }
}
