use std::fmt::{self, Display, Formatter};

use super::ForeignMessage;

/// Access to a global of the instance: the globals of the middlewares (points used, points limit,
/// breakpoint value, stack counter), and the memory export.
///
/// These globals are created by the executor's own middlewares, so in practice these errors do
/// not happen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GlobalAccessError {
    /// `Missing export {name}` (Wasmer's `ExportError::Missing`).
    ///
    /// `name` is one of the executor's global names, or, for the memory, the name under which the
    /// contract exports it (contract-controlled, but taken from the instance's own exports, so it
    /// cannot be missing).
    Missing { name: String },

    /// `Incompatible Export Type` (Wasmer's `ExportError::IncompatibleType`).
    IncompatibleType,

    /// `Value is not of Wasm type i64` (Wasmer's `TryFrom<Value> for u64`).
    NotI64,

    /// OPEN: the message of the `RuntimeError` of Wasmer's `Global::set`: `cross-``Store`` values
    /// are not supported`, `Attempted to set an immutable global`, or `Attempted to operate on a
    /// global of type {expected} as a global of type {found}`. Deterministic.
    Set(ForeignMessage),
}

impl GlobalAccessError {
    /// Whether the text of the error is fully defined by this crate.
    pub fn is_closed(&self) -> bool {
        !matches!(self, GlobalAccessError::Set(_))
    }

    /// The code of the error, within the range of 10 that the error containing it gives it (see
    /// `error_code`).
    pub fn code_offset(&self) -> super::ErrorCode {
        match self {
            GlobalAccessError::Missing { .. } => 1,
            GlobalAccessError::IncompatibleType => 2,
            GlobalAccessError::NotI64 => 3,
            GlobalAccessError::Set(_) => 4,
        }
    }
}

impl Display for GlobalAccessError {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        match self {
            GlobalAccessError::Missing { name } => write!(f, "Missing export {name}"),
            GlobalAccessError::IncompatibleType => f.write_str("Incompatible Export Type"),
            GlobalAccessError::NotI64 => f.write_str("Value is not of Wasm type i64"),
            GlobalAccessError::Set(message) => message.fmt(f),
        }
    }
}

impl std::error::Error for GlobalAccessError {}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pins every message: see the module documentation of `error`.
    #[test]
    fn messages_are_the_specified_ones() {
        use GlobalAccessError::*;
        let cases: Vec<(GlobalAccessError, &str)> = vec![
            (
                Missing {
                    name: "points_used".to_string(),
                },
                "Missing export points_used",
            ),
            (IncompatibleType, "Incompatible Export Type"),
            (NotI64, "Value is not of Wasm type i64"),
            (Set(ForeignMessage("g".to_string())), "g"),
        ];
        for (error, expected) in cases {
            assert_eq!(error.to_string(), expected, "{error:?}");
        }
    }
}
