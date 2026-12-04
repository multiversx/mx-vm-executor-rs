use std::fmt::{self, Display, Formatter};

use super::{
    CodedError, ErrorCode, ForeignMessage, GlobalAccessError, PREFIX_INSTANCE_CREATION,
    ShortMessage, format_with, write_long,
};

/// The steps that both ways of creating an instance share, from wasm bytes
/// ([`InstanceCreationError`](super::InstanceCreationError)) and from the cache
/// ([`InstanceFromCacheError`](super::InstanceFromCacheError)): reading the executor's config,
/// instantiating the module, and checking the instance.
///
/// Its legacy text is reported as is, with no prefix. Its short message takes the prefix of the
/// operation it is part of (creation from wasm, or from the cache).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstanceSetupError {
    /// `failed to acquire lock for reading instance config` (a poisoned lock).
    InstanceConfigReadLock,

    /// OPEN: Wasmer's `InstantiationError`. For a link error, the text holds the import's module and
    /// field names, from the contract (`Error while importing "{module}"."{name}": ...`).
    /// Deterministic.
    Instantiation(ForeignMessage),

    /// OPEN: Wasmer's link error for an import that the import object does not have:
    /// `Error while importing "{module}"."{name}": unknown import. Expected {type}`. Deterministic.
    UnknownImport(ForeignMessage),

    /// OPEN: Wasmer's link error for an import of the import object, with another type:
    /// `Error while importing "{module}"."{name}": incompatible import type. Expected {type} but
    /// received {type}`. Deterministic.
    IncompatibleImport(ForeignMessage),

    /// `{error}`: setting the initial points limit (the gas limit of the compilation options).
    Global(GlobalAccessError),

    /// `no memory declared in smart contract`
    NoMemory,

    /// `more than one memory declared in smart contract`
    MultipleMemories,

    /// `memory size exceeds maximum allowed`
    MemoryTooLarge,

    /// OPEN (contract-controlled): `invalid function (invalid name): {name}`, the exported name as
    /// written in the contract, with NUL written as `\0`. Deterministic.
    InvalidExportName { name: String },
}

impl InstanceSetupError {
    /// Whether the text of the error is fully defined by this crate.
    pub fn is_closed(&self) -> bool {
        use InstanceSetupError::*;
        match self {
            Instantiation(_)
            | UnknownImport(_)
            | IncompatibleImport(_)
            | InvalidExportName { .. } => false,
            Global(error) => error.is_closed(),
            InstanceConfigReadLock | NoMemory | MultipleMemories | MemoryTooLarge => true,
        }
    }
}

impl InstanceSetupError {
    /// Writes the legacy message (see [`CodedError::legacy_message`]): frozen.
    pub(crate) fn fmt_legacy(&self, f: &mut Formatter) -> fmt::Result {
        use InstanceSetupError::*;
        match self {
            InstanceConfigReadLock => {
                f.write_str("failed to acquire lock for reading instance config")
            }
            Instantiation(message) | UnknownImport(message) | IncompatibleImport(message) => {
                message.fmt(f)
            }
            Global(error) => error.fmt(f),
            NoMemory => f.write_str("no memory declared in smart contract"),
            MultipleMemories => f.write_str("more than one memory declared in smart contract"),
            MemoryTooLarge => f.write_str("memory size exceeds maximum allowed"),
            InvalidExportName { name } => write!(
                f,
                "invalid function (invalid name): {}",
                name.replace('\0', "\\0")
            ),
        }
    }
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

    fn legacy_message(&self) -> String {
        format_with(|f| self.fmt_legacy(f))
    }
}

impl From<GlobalAccessError> for InstanceSetupError {
    fn from(error: GlobalAccessError) -> Self {
        InstanceSetupError::Global(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pins every message: see the module documentation of `error`.
    #[test]
    fn messages_are_the_specified_ones() {
        use InstanceSetupError::*;
        let cases: Vec<(InstanceSetupError, &str)> = vec![
            (
                InstanceConfigReadLock,
                "failed to acquire lock for reading instance config",
            ),
            (
                Instantiation(ForeignMessage("link error".to_string())),
                "link error",
            ),
            (
                Global(GlobalAccessError::Missing {
                    name: "points_limit".to_string(),
                }),
                "Missing export points_limit",
            ),
            (NoMemory, "no memory declared in smart contract"),
            (
                MultipleMemories,
                "more than one memory declared in smart contract",
            ),
            (MemoryTooLarge, "memory size exceeds maximum allowed"),
            (
                InvalidExportName {
                    name: "a\0b".to_string(),
                },
                "invalid function (invalid name): a\\0b",
            ),
        ];
        for (error, expected) in cases {
            assert_eq!(error.legacy_message(), expected, "{error:?}");
        }
    }
}
