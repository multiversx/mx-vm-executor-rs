use std::fmt::{self, Display, Formatter};

use super::{CodedError, ErrorCode, ForeignMessage};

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

impl Display for InstanceResetError {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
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

impl std::error::Error for InstanceResetError {}

impl CodedError for InstanceResetError {
    fn code(&self) -> ErrorCode {
        match self {
            InstanceResetError::InstanceConfigReadLock => 601,
            InstanceResetError::InstanceConfigChanged => 602,
            InstanceResetError::Failed(_) => 603,
        }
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
            assert_eq!(error.to_string(), expected, "{error:?}");
        }
    }
}
