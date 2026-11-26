use std::fmt::{self, Display, Formatter};

use super::{CodedError, ErrorCode, ForeignMessage, InstanceSetupError};

/// Creating an instance from the cache (`ExecutorLegacy::new_instance_from_cache`): the cache
/// header, deserialization, then the steps shared with creation from wasm.
///
/// The cache is local to each node, so whether these errors happen can differ between nodes, even
/// for the closed ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstanceFromCacheError {
    /// `cached module has no instance config header`
    CacheHeaderMissing,

    /// `cached module header is truncated`
    CacheHeaderTruncated,

    /// `cached module header is corrupted`
    CacheHeaderCorrupted,

    /// `cached module was compiled under a different instance config`
    CacheConfigMismatch,

    /// OPEN: Wasmer's `DeserializeError`.
    CacheDeserialize(ForeignMessage),

    /// `{error}`: reading the config, instantiation, and the checks on the instance.
    Setup(InstanceSetupError),
}

impl InstanceFromCacheError {
    /// Whether the text of the error is fully defined by this crate.
    pub fn is_closed(&self) -> bool {
        use InstanceFromCacheError::*;
        match self {
            CacheDeserialize(_) => false,
            Setup(error) => error.is_closed(),
            CacheHeaderMissing | CacheHeaderTruncated | CacheHeaderCorrupted
            | CacheConfigMismatch => true,
        }
    }
}

impl Display for InstanceFromCacheError {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        use InstanceFromCacheError::*;
        match self {
            CacheHeaderMissing => f.write_str("cached module has no instance config header"),
            CacheHeaderTruncated => f.write_str("cached module header is truncated"),
            CacheHeaderCorrupted => f.write_str("cached module header is corrupted"),
            CacheConfigMismatch => {
                f.write_str("cached module was compiled under a different instance config")
            }
            CacheDeserialize(message) => message.fmt(f),
            Setup(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for InstanceFromCacheError {}

impl CodedError for InstanceFromCacheError {
    fn code(&self) -> ErrorCode {
        use InstanceFromCacheError::*;
        match self {
            CacheHeaderMissing => 401,
            CacheHeaderTruncated => 402,
            CacheHeaderCorrupted => 403,
            CacheConfigMismatch => 404,
            CacheDeserialize(_) => 405,
            Setup(error) => error.code(),
        }
    }
}

impl From<InstanceSetupError> for InstanceFromCacheError {
    fn from(error: InstanceSetupError) -> Self {
        InstanceFromCacheError::Setup(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pins every message: see the module documentation of `error`.
    #[test]
    fn messages_are_the_specified_ones() {
        use InstanceFromCacheError::*;
        let cases: Vec<(InstanceFromCacheError, &str)> = vec![
            (
                CacheHeaderMissing,
                "cached module has no instance config header",
            ),
            (CacheHeaderTruncated, "cached module header is truncated"),
            (CacheHeaderCorrupted, "cached module header is corrupted"),
            (
                CacheConfigMismatch,
                "cached module was compiled under a different instance config",
            ),
            (CacheDeserialize(ForeignMessage("d".to_string())), "d"),
            (
                Setup(InstanceSetupError::NoMemory),
                "no memory declared in smart contract",
            ),
        ];
        for (error, expected) in cases {
            assert_eq!(error.to_string(), expected, "{error:?}");
        }
    }
}
