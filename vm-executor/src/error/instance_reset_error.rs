use std::fmt::{self, Display, Formatter};

use super::{
    CodedError, ErrorCode, ForeignMessage, PREFIX_INSTANCE_RESET, ShortMessage, write_long,
};

/// Resetting an instance for reuse, a warm instance (`InstanceLegacy::reset`).
///
/// After any of these, the instance must be dropped: the host creates a new one instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstanceResetError {
    /// The lock of the instance config is poisoned.
    InstanceConfigReadLock,

    /// The executor's instance config changed since the instance was created.
    InstanceConfigChanged,

    /// The Wasmer fork's `Instance::reset` failed. Its error is in the details: the OS error of a
    /// memory region, the reason of an invalid memory, a trap code's text, `unexpected memory
    /// error` or `unexpected trap`.
    Failed(ForeignMessage),
}

impl Display for InstanceResetError {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        let details = match self {
            InstanceResetError::Failed(message) => Some(message.0.clone()),
            _ => None,
        };
        write_long(f, self.short_message(), details)
    }
}

impl std::error::Error for InstanceResetError {}

impl CodedError for InstanceResetError {
    fn code(&self) -> ErrorCode {
        match self {
            InstanceResetError::InstanceConfigReadLock => ErrorCode::ResetInstanceConfigReadLock,
            InstanceResetError::InstanceConfigChanged => ErrorCode::InstanceConfigChanged,
            InstanceResetError::Failed(_) => ErrorCode::ResetFailed,
        }
    }

    fn short_message(&self) -> ShortMessage {
        let reason = match self {
            InstanceResetError::InstanceConfigReadLock => "config lock poisoned",
            InstanceResetError::InstanceConfigChanged => "config changed",
            InstanceResetError::Failed(_) => "reset failed",
        };
        ShortMessage {
            prefix: PREFIX_INSTANCE_RESET,
            reason,
        }
    }
}
