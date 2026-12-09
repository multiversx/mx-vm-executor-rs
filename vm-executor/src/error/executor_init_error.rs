use std::fmt::{self, Display, Formatter};

use super::{CodedError, ErrorCode, PREFIX_EXECUTOR_INIT, ShortMessage};

/// Creating and configuring an executor (`ExecutorService::new_executor`,
/// `ExecutorLegacy::set_vm_hooks_ptr`, `ExecutorLegacy::set_instance_config`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecutorInitError {
    /// The VM hooks were already set: an executor takes them once.
    VMHooksAlreadySet,

    /// The lock of the instance config is poisoned, when setting it.
    InstanceConfigWriteLock,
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
}
