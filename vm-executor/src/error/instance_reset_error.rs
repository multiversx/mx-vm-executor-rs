use std::fmt::{self, Display, Formatter};

use super::{
    CodedError, ErrorCode, ForeignMessage, PREFIX_INSTANCE_RESET, ShortMessage, format_with,
    write_long,
};

/// Resetting an instance for reuse, a warm instance (`InstanceLegacy::reset`).
///
/// After any of these, the instance must be dropped: the host creates a new one instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstanceResetError {
    /// `failed to acquire lock for reading instance config` (a poisoned lock).
    InstanceConfigReadLock,

    /// `instance config changed since the instance was created`
    InstanceConfigChanged,

    /// OPEN: the error of the Wasmer fork's `Instance::reset`: the OS error of a memory region,
    /// the reason of an invalid memory, a trap code's text, `unexpected memory error` or
    /// `unexpected trap`. The OS error is NOT deterministic.
    Failed(ForeignMessage),
}

impl InstanceResetError {
    /// Whether the text of the error is fully defined by this crate.
    pub fn is_closed(&self) -> bool {
        !matches!(self, InstanceResetError::Failed(_))
    }
}

impl InstanceResetError {
    /// Writes the legacy message (see [`CodedError::legacy_message`]): frozen.
    pub(crate) fn fmt_legacy(&self, f: &mut Formatter) -> fmt::Result {
        use InstanceResetError::*;
        match self {
            InstanceConfigReadLock => {
                f.write_str("failed to acquire lock for reading instance config")
            }
            InstanceConfigChanged => {
                f.write_str("instance config changed since the instance was created")
            }
            Failed(message) => message.fmt(f),
        }
    }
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

    fn legacy_message(&self) -> String {
        format_with(|f| self.fmt_legacy(f))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pins every message: see the module documentation of `error`.
    #[test]
    fn messages_are_the_specified_ones() {
        use InstanceResetError::*;
        let cases: Vec<(InstanceResetError, &str)> = vec![
            (
                InstanceConfigReadLock,
                "failed to acquire lock for reading instance config",
            ),
            (
                InstanceConfigChanged,
                "instance config changed since the instance was created",
            ),
            (Failed(ForeignMessage("r".to_string())), "r"),
        ];
        for (error, expected) in cases {
            assert_eq!(error.legacy_message(), expected, "{error:?}");
        }
    }
}
