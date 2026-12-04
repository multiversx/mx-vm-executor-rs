use std::fmt::{self, Display, Formatter};

use super::{CodedError, ErrorCode, PREFIX_EXECUTOR_INIT, ShortMessage, format_with};

/// Creating and configuring an executor (`ExecutorService::new_executor`,
/// `ExecutorLegacy::set_vm_hooks_ptr`, `ExecutorLegacy::set_instance_config`).
///
/// All closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecutorInitError {
    /// `WasmerExecutor already set vmhooks, further configuration not allowed`
    VMHooksAlreadySet,

    /// `Failed to acquire lock for setting instance config` (a poisoned lock).
    InstanceConfigWriteLock,
}

impl ExecutorInitError {
    /// Whether the text of the error is fully defined by this crate: always.
    pub fn is_closed(&self) -> bool {
        true
    }
}

impl ExecutorInitError {
    /// Writes the legacy message (see [`CodedError::legacy_message`]): frozen.
    pub(crate) fn fmt_legacy(&self, f: &mut Formatter) -> fmt::Result {
        match self {
            ExecutorInitError::VMHooksAlreadySet => {
                f.write_str("WasmerExecutor already set vmhooks, further configuration not allowed")
            }
            ExecutorInitError::InstanceConfigWriteLock => {
                f.write_str("Failed to acquire lock for setting instance config")
            }
        }
    }
}

impl Display for ExecutorInitError {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        write!(f, "{}", self.short_message())
    }
}

impl std::error::Error for ExecutorInitError {}

impl CodedError for ExecutorInitError {
    fn code(&self) -> ErrorCode {
        match self {
            ExecutorInitError::VMHooksAlreadySet => ErrorCode::VMHooksAlreadySet,
            ExecutorInitError::InstanceConfigWriteLock => ErrorCode::InstanceConfigWriteLock,
        }
    }

    fn short_message(&self) -> ShortMessage {
        let reason = match self {
            ExecutorInitError::VMHooksAlreadySet => "vm hooks already set",
            ExecutorInitError::InstanceConfigWriteLock => "config lock poisoned",
        };
        ShortMessage {
            prefix: PREFIX_EXECUTOR_INIT,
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
        use ExecutorInitError::*;
        let cases: Vec<(ExecutorInitError, &str)> = vec![
            (
                VMHooksAlreadySet,
                "WasmerExecutor already set vmhooks, further configuration not allowed",
            ),
            (
                InstanceConfigWriteLock,
                "Failed to acquire lock for setting instance config",
            ),
        ];
        for (error, expected) in cases {
            assert_eq!(error.legacy_message(), expected, "{error:?}");
        }
    }
}
