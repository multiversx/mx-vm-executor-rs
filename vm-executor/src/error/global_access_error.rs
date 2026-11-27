use std::fmt::{self, Display, Formatter};

use super::{ErrorCode, ForeignMessage};

/// Access to a global of the instance: the globals of the middlewares (points used, points limit,
/// breakpoint value, stack counter), and the memory export.
///
/// These globals are created by the executor's own middlewares, so in practice these errors do
/// not happen.
///
/// Only found inside other errors: its `Display` is its legacy message, and its short reason and
/// details are those of the error containing it.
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

    /// The reason of the short message of the error containing it (an access to a global or to
    /// the memory).
    pub fn reason(&self) -> &'static str {
        match self {
            GlobalAccessError::Missing { .. } => "missing export",
            GlobalAccessError::IncompatibleType => "incompatible export type",
            GlobalAccessError::NotI64 => "export value not i64",
            GlobalAccessError::Set(_) => "global set failed",
        }
    }

    /// The reason of the short message, when resetting the stack counter.
    pub fn stack_counter_reason(&self) -> &'static str {
        match self {
            GlobalAccessError::Missing { .. } => "stack counter missing",
            GlobalAccessError::IncompatibleType => "stack counter type mismatch",
            GlobalAccessError::NotI64 => "stack counter not i64",
            GlobalAccessError::Set(_) => "stack counter set failed",
        }
    }

    /// The details of the long message of the error containing it.
    pub fn details(&self) -> Option<String> {
        match self {
            GlobalAccessError::Missing { name } => Some(name.clone()),
            GlobalAccessError::Set(message) => Some(message.0.clone()),
            GlobalAccessError::IncompatibleType | GlobalAccessError::NotI64 => None,
        }
    }

    /// The code of the error, setting the initial points limit of a new instance.
    pub fn setup_code(&self) -> ErrorCode {
        match self {
            GlobalAccessError::Missing { .. } => ErrorCode::SetupGlobalMissing,
            GlobalAccessError::IncompatibleType => ErrorCode::SetupGlobalIncompatibleType,
            GlobalAccessError::NotI64 => ErrorCode::SetupGlobalNotI64,
            GlobalAccessError::Set(_) => ErrorCode::SetupGlobalSet,
        }
    }

    /// The code of the error, on an instance: the globals of the middlewares, and the memory.
    pub fn runtime_code(&self) -> ErrorCode {
        match self {
            GlobalAccessError::Missing { .. } => ErrorCode::RuntimeGlobalMissing,
            GlobalAccessError::IncompatibleType => ErrorCode::RuntimeGlobalIncompatibleType,
            GlobalAccessError::NotI64 => ErrorCode::RuntimeGlobalNotI64,
            GlobalAccessError::Set(_) => ErrorCode::RuntimeGlobalSet,
        }
    }

    /// The code of the error, resetting the stack counter at the start of a call.
    pub fn stack_counter_code(&self) -> ErrorCode {
        match self {
            GlobalAccessError::Missing { .. } => ErrorCode::StackCounterMissing,
            GlobalAccessError::IncompatibleType => ErrorCode::StackCounterIncompatibleType,
            GlobalAccessError::NotI64 => ErrorCode::StackCounterNotI64,
            GlobalAccessError::Set(_) => ErrorCode::StackCounterSet,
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
