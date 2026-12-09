use std::fmt::{self, Display, Formatter};

use super::{
    CodedError, ErrorCode, ForeignMessage, GlobalAccessError, PREFIX_INSTANCE_CREATION,
    ShortMessage, write_long,
};

/// The steps that both ways of creating an instance share, from wasm bytes
/// ([`InstanceCreationError`](super::InstanceCreationError)) and from the cache
/// ([`InstanceFromCacheError`](super::InstanceFromCacheError)): reading the executor's config,
/// instantiating the module, and checking the instance.
///
/// Its short message takes the prefix of the operation it is part of (creation from wasm, or from
/// the cache).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstanceSetupError {
    /// The lock of the instance config is poisoned.
    InstanceConfigReadLock,

    /// Instantiation failed, other than for the imports below. The details are Wasmer's
    /// `InstantiationError`.
    Instantiation(ForeignMessage),

    /// An import that the import object does not have. The details are Wasmer's link error:
    /// `Error while importing "{module}"."{name}": unknown import. Expected {type}`.
    UnknownImport(ForeignMessage),

    /// An import of the import object, with another type. The details are Wasmer's link error:
    /// `Error while importing "{module}"."{name}": incompatible import type. Expected {type} but
    /// received {type}`.
    IncompatibleImport(ForeignMessage),

    /// Setting the initial points limit (the gas limit of the compilation options).
    Global(GlobalAccessError),

    /// The contract has no memory.
    NoMemory,

    /// The contract has more than one memory.
    MultipleMemories,

    /// The memory of the contract is larger than allowed.
    MemoryTooLarge,

    /// An exported function name that is not allowed. The details are the name, as written in the
    /// contract, with NUL written as `\0`.
    InvalidExportName { name: String },
}

impl InstanceSetupError {
    /// The reason of the short message of the error containing it.
    pub fn reason(&self) -> &'static str {
        use InstanceSetupError::*;
        match self {
            InstanceConfigReadLock => "config lock poisoned",
            Instantiation(_) => "instantiation failed",
            UnknownImport(_) => "unknown import",
            IncompatibleImport(_) => "import signature mismatch",
            Global(error) => error.reason(),
            NoMemory => "no memory",
            MultipleMemories => "multiple memories",
            MemoryTooLarge => "memory too large",
            InvalidExportName { .. } => "invalid export name",
        }
    }

    /// The details of the long message of the error containing it.
    pub fn details(&self) -> Option<String> {
        use InstanceSetupError::*;
        match self {
            Instantiation(message) | UnknownImport(message) | IncompatibleImport(message) => {
                Some(message.0.clone())
            }
            Global(error) => error.details(),
            InvalidExportName { name } => Some(name.replace('\0', "\\0")),
            InstanceConfigReadLock | NoMemory | MultipleMemories | MemoryTooLarge => None,
        }
    }
}

/// On its own (it is always reported inside another error), with the prefix of the creation.
impl Display for InstanceSetupError {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        write_long(f, self.short_message(), self.details())
    }
}

impl std::error::Error for InstanceSetupError {}

impl CodedError for InstanceSetupError {
    fn code(&self) -> ErrorCode {
        use InstanceSetupError::*;
        match self {
            InstanceConfigReadLock => ErrorCode::SetupInstanceConfigReadLock,
            Instantiation(_) => ErrorCode::Instantiation,
            UnknownImport(_) => ErrorCode::UnknownImport,
            IncompatibleImport(_) => ErrorCode::IncompatibleImport,
            NoMemory => ErrorCode::NoMemory,
            MultipleMemories => ErrorCode::MultipleMemories,
            MemoryTooLarge => ErrorCode::MemoryTooLarge,
            InvalidExportName { .. } => ErrorCode::InvalidExportName,
            Global(error) => error.setup_code(),
        }
    }

    fn short_message(&self) -> ShortMessage {
        ShortMessage {
            prefix: PREFIX_INSTANCE_CREATION,
            reason: self.reason(),
        }
    }
}

impl From<GlobalAccessError> for InstanceSetupError {
    fn from(error: GlobalAccessError) -> Self {
        InstanceSetupError::Global(error)
    }
}
