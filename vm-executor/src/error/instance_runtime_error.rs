use std::fmt::{self, Display, Formatter};

use super::{ForeignMessage, GlobalAccessError};

/// Everything done with an instance once it exists (the methods of `InstanceLegacy`): calls, gas,
/// breakpoints, memory, reset and caching.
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

    // ---------------------------------------------------------------------------------------------
    // Reset
    // ---------------------------------------------------------------------------------------------
    /// `failed to acquire lock for reading instance config` (a poisoned lock).
    InstanceConfigReadLock,

    /// `instance config changed since the instance was created`
    InstanceConfigChanged,

    /// OPEN: the error of the Wasmer fork's `Instance::reset`: the OS error of a memory region,
    /// the reason of an invalid memory, a trap code's text, `unexpected memory error` or
    /// `unexpected trap`. The OS error is NOT deterministic.
    Reset(ForeignMessage),

    // ---------------------------------------------------------------------------------------------
    // Cache
    // ---------------------------------------------------------------------------------------------
    /// OPEN: Wasmer's `SerializeError`.
    CacheSerialize(ForeignMessage),
}

impl InstanceRuntimeError {
    /// Whether the text of the error is fully defined by this crate.
    pub fn is_closed(&self) -> bool {
        use InstanceRuntimeError::*;
        match self {
            CallFailed(_) | MemoryGrow(_) | Reset(_) | CacheSerialize(_) => false,
            Global(error) | StackCounterReset(error) => error.is_closed(),
            FunctionNotFound
            | UnknownBreakpointValue
            | InstanceConfigReadLock
            | InstanceConfigChanged => true,
        }
    }
}

impl Display for InstanceRuntimeError {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        use InstanceRuntimeError::*;
        match self {
            FunctionNotFound => f.write_str("function not found"),
            CallFailed(message) => message.fmt(f),

            Global(error) => error.fmt(f),
            StackCounterReset(error) => write!(f, "stack counter cannot be reset: {error}"),
            UnknownBreakpointValue => f.write_str("unknown breakpoint"),
            MemoryGrow(message) => message.fmt(f),

            InstanceConfigReadLock => {
                f.write_str("failed to acquire lock for reading instance config")
            }
            InstanceConfigChanged => {
                f.write_str("instance config changed since the instance was created")
            }
            Reset(message) => message.fmt(f),

            CacheSerialize(message) => message.fmt(f),
        }
    }
}

impl std::error::Error for InstanceRuntimeError {}

impl From<GlobalAccessError> for InstanceRuntimeError {
    fn from(error: GlobalAccessError) -> Self {
        InstanceRuntimeError::Global(error)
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
            (
                InstanceConfigReadLock,
                "failed to acquire lock for reading instance config",
            ),
            (
                InstanceConfigChanged,
                "instance config changed since the instance was created",
            ),
            (Reset(foreign("r")), "r"),
            (CacheSerialize(foreign("s")), "s"),
        ];
        for (error, expected) in cases {
            assert_eq!(error.to_string(), expected, "{error:?}");
        }
    }
}
