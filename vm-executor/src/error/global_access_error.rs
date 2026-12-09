use std::fmt::{self, Display, Formatter};

use super::{ErrorCode, ForeignMessage};

/// Access to a global of the instance: the globals of the middlewares (points used, points limit,
/// breakpoint value, stack counter), and the memory export.
///
/// These globals are created by the executor's own middlewares, so in practice these errors do
/// not happen.
///
/// Only found inside other errors, which take their code, short reason and details from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GlobalAccessError {
    /// Wasmer's `ExportError::Missing`.
    ///
    /// `name` is one of the executor's global names, or, for the memory, the name under which the
    /// contract exports it (contract-controlled, but taken from the instance's own exports, so it
    /// cannot be missing).
    Missing { name: String },

    /// Wasmer's `ExportError::IncompatibleType`.
    IncompatibleType,

    /// The value is not an `i64` (Wasmer's `TryFrom<Value> for u64`).
    NotI64,

    /// Wasmer's `Global::set` failed. The details are the message of its `RuntimeError`.
    Set(ForeignMessage),
}

impl GlobalAccessError {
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

/// The reason, then the details, if any.
impl Display for GlobalAccessError {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        match self.details() {
            Some(details) => write!(f, "{}: {details}", self.reason()),
            None => f.write_str(self.reason()),
        }
    }
}

impl std::error::Error for GlobalAccessError {}
