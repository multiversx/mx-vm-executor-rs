/// Represents the reason why execution of a WASM instance was interrupted.
///
/// Used by the legacy executor interface to communicate breakpoint causes
/// between the WASM runtime and the high-level VM.
///
/// TODO: move to wasmer-prod, and hide it from the VM implementation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreakpointValueLegacy {
    /// Lack of a breakpoint
    None = 0,

    /// Failure indicated by the high-level VM (in the VMHooks).
    ExecutionFailed = 1,

    /// Stopping execution due to an async call.
    AsyncCall = 2,

    /// Stopping due to an error signalled by the contract.
    SignalError = 3,

    /// Stopping due to gas being exhausted.
    OutOfGas = 4,

    /// Stopping due to over-allocation of WASM memory.
    MemoryLimit = 5,

    /// Stopping because the nested wasm calls exceeded the maximum stack depth.
    StackDepth = 6,

    /// Stopping because the estimated stack frames exceeded the stack weight budget.
    StackWeight = 7,
}

impl BreakpointValueLegacy {
    pub fn as_u64(self) -> u64 {
        self as u64
    }
}

impl TryFrom<u64> for BreakpointValueLegacy {
    type Error = String;

    fn try_from(value: u64) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(BreakpointValueLegacy::None),
            1 => Ok(BreakpointValueLegacy::ExecutionFailed),
            2 => Ok(BreakpointValueLegacy::AsyncCall),
            3 => Ok(BreakpointValueLegacy::SignalError),
            4 => Ok(BreakpointValueLegacy::OutOfGas),
            5 => Ok(BreakpointValueLegacy::MemoryLimit),
            6 => Ok(BreakpointValueLegacy::StackDepth),
            7 => Ok(BreakpointValueLegacy::StackWeight),
            _ => Err("unknown breakpoint".to_string()),
        }
    }
}
