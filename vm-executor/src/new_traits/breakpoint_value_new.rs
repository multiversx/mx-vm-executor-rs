use crate::{BreakpointValueLegacy, InstanceRuntimeError};

/// Represents the reason the executor itself interrupted execution.
///
/// Unlike [`BreakpointValueLegacy`], this only covers the interruptions raised by the
/// executor's own middlewares. Everything the high-level VM signals travels as a
/// [`crate::VMHooksEarlyExit`] instead.
///
/// The discriminants are the values the middlewares write into the instance's breakpoint
/// global, so that [`BreakpointValue::as_u64`] and [`TryFrom<u64>`] are inverses of each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreakpointValue {
    /// Lack of a breakpoint
    None = 0,

    /// Stopping due to gas being exhausted.
    OutOfGas = 4,

    /// Stopping due to over-allocation of WASM memory.
    MemoryLimit = 5,

    /// Stopping because the estimated stack frames of the nested wasm calls exceeded the budget
    /// of the stack model.
    StackLimit = 6,
}

impl BreakpointValue {
    /// The value as stored in the breakpoint global.
    pub fn as_u64(self) -> u64 {
        self as u64
    }

    /// The same breakpoint in the legacy enum, which also carries the values hooks set.
    pub fn to_legacy(self) -> BreakpointValueLegacy {
        match self {
            BreakpointValue::None => BreakpointValueLegacy::None,
            BreakpointValue::OutOfGas => BreakpointValueLegacy::OutOfGas,
            BreakpointValue::MemoryLimit => BreakpointValueLegacy::MemoryLimit,
            BreakpointValue::StackLimit => BreakpointValueLegacy::StackLimit,
        }
    }
}

/// Fails with [`InstanceRuntimeError::UnknownBreakpointValue`] when the breakpoint global holds a
/// value that is not a [`BreakpointValue`], as [`BreakpointValueLegacy`] does.
impl TryFrom<u64> for BreakpointValue {
    type Error = InstanceRuntimeError;

    fn try_from(value: u64) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(BreakpointValue::None),
            4 => Ok(BreakpointValue::OutOfGas),
            5 => Ok(BreakpointValue::MemoryLimit),
            6 => Ok(BreakpointValue::StackLimit),
            _ => Err(InstanceRuntimeError::UnknownBreakpointValue),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [BreakpointValue; 4] = [
        BreakpointValue::None,
        BreakpointValue::OutOfGas,
        BreakpointValue::MemoryLimit,
        BreakpointValue::StackLimit,
    ];

    #[test]
    fn breakpoint_value_round_trip() {
        for value in ALL {
            assert_eq!(BreakpointValue::try_from(value.as_u64()).ok(), Some(value));
        }
    }

    #[test]
    fn breakpoint_value_agrees_with_legacy() {
        for value in ALL {
            assert_eq!(value.as_u64(), value.to_legacy().as_u64());
        }
    }
}
