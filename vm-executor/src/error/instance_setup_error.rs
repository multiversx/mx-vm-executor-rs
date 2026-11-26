use std::fmt::{self, Display, Formatter};

use super::{CodedError, ErrorCode, ForeignMessage, GlobalAccessError};

/// The steps that both ways of creating an instance share, from wasm bytes
/// ([`InstanceCreationError`](super::InstanceCreationError)) and from the cache
/// ([`InstanceFromCacheError`](super::InstanceFromCacheError)): reading the executor's config,
/// instantiating the module, and checking the instance.
///
/// Its text is reported as is, with no prefix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstanceSetupError {
    /// `failed to acquire lock for reading instance config` (a poisoned lock).
    InstanceConfigReadLock,

    /// OPEN: Wasmer's `InstantiationError`. For a link error, the text holds the import's module and
    /// field names, from the contract (`Error while importing "{module}"."{name}": ...`).
    /// Deterministic.
    Instantiation(ForeignMessage),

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
            Instantiation(_) | InvalidExportName { .. } => false,
            Global(error) => error.is_closed(),
            InstanceConfigReadLock | NoMemory | MultipleMemories | MemoryTooLarge => true,
        }
    }
}

impl Display for InstanceSetupError {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        use InstanceSetupError::*;
        match self {
            InstanceConfigReadLock => {
                f.write_str("failed to acquire lock for reading instance config")
            }
            Instantiation(message) => message.fmt(f),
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

impl std::error::Error for InstanceSetupError {}

impl CodedError for InstanceSetupError {
    fn code(&self) -> ErrorCode {
        use InstanceSetupError::*;
        match self {
            InstanceConfigReadLock => 301,
            Instantiation(_) => 302,
            NoMemory => 303,
            MultipleMemories => 304,
            MemoryTooLarge => 305,
            InvalidExportName { .. } => 306,
            Global(error) => 310 + error.code_offset(),
        }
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
            assert_eq!(error.to_string(), expected, "{error:?}");
        }
    }
}
