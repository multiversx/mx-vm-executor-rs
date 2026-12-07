use std::fmt::{self, Display, Formatter};

use super::{
    CodedError, ErrorCode, ForeignMessage, InstanceSetupError, PREFIX_INSTANCE_FROM_CACHE,
    ShortMessage, format_with, write_long,
};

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

    /// `cache artifact is empty`: the host passed no bytes. No instance has ever serialized to
    /// nothing, so this is a bug of the host, caught before it reaches the deserializer. Only
    /// the new traits check it.
    CacheArtifactEmpty,

    /// `no executor: this context is not meant to run contracts`: as
    /// [`InstanceCreationError::NoExecutor`](super::InstanceCreationError::NoExecutor).
    NoExecutor,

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
            | CacheConfigMismatch | CacheArtifactEmpty | NoExecutor => true,
        }
    }
}

impl InstanceFromCacheError {
    /// Writes the legacy message (see [`CodedError::legacy_message`]): frozen.
    pub(crate) fn fmt_legacy(&self, f: &mut Formatter) -> fmt::Result {
        use InstanceFromCacheError::*;
        match self {
            CacheHeaderMissing => f.write_str("cached module has no instance config header"),
            CacheHeaderTruncated => f.write_str("cached module header is truncated"),
            CacheHeaderCorrupted => f.write_str("cached module header is corrupted"),
            CacheConfigMismatch => {
                f.write_str("cached module was compiled under a different instance config")
            }
            CacheDeserialize(message) => message.fmt(f),
            CacheArtifactEmpty => f.write_str("cache artifact is empty"),
            NoExecutor => f.write_str(super::instance_creation_error::NO_EXECUTOR),
            Setup(error) => error.fmt_legacy(f),
        }
    }
}

impl Display for InstanceFromCacheError {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        use InstanceFromCacheError::*;
        let details = match self {
            CacheDeserialize(message) => Some(message.0.clone()),
            Setup(error) => error.details(),
            CacheHeaderMissing | CacheHeaderTruncated | CacheHeaderCorrupted
            | CacheConfigMismatch | CacheArtifactEmpty | NoExecutor => None,
        };
        write_long(f, self.short_message(), details)
    }
}

impl std::error::Error for InstanceFromCacheError {}

impl CodedError for InstanceFromCacheError {
    fn code(&self) -> ErrorCode {
        use InstanceFromCacheError::*;
        match self {
            CacheHeaderMissing => ErrorCode::CacheHeaderMissing,
            CacheHeaderTruncated => ErrorCode::CacheHeaderTruncated,
            CacheHeaderCorrupted => ErrorCode::CacheHeaderCorrupted,
            CacheConfigMismatch => ErrorCode::CacheConfigMismatch,
            CacheDeserialize(_) => ErrorCode::CacheDeserialize,
            CacheArtifactEmpty => ErrorCode::CacheArtifactEmpty,
            NoExecutor => ErrorCode::FromCacheNoExecutor,
            Setup(error) => error.code(),
        }
    }

    fn short_message(&self) -> ShortMessage {
        use InstanceFromCacheError::*;
        let reason = match self {
            CacheHeaderMissing => "cache header missing",
            CacheHeaderTruncated => "cache header truncated",
            CacheHeaderCorrupted => "cache header corrupted",
            CacheConfigMismatch => "cache config mismatch",
            CacheDeserialize(_) => "deserialization failed",
            CacheArtifactEmpty => "cache artifact empty",
            NoExecutor => "no executor",
            Setup(error) => error.reason(),
        };
        ShortMessage {
            prefix: PREFIX_INSTANCE_FROM_CACHE,
            reason,
        }
    }

    fn legacy_message(&self) -> String {
        format_with(|f| self.fmt_legacy(f))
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
            (CacheArtifactEmpty, "cache artifact is empty"),
            (
                NoExecutor,
                "no executor: this context is not meant to run contracts",
            ),
            (
                Setup(InstanceSetupError::NoMemory),
                "no memory declared in smart contract",
            ),
        ];
        for (error, expected) in cases {
            assert_eq!(error.legacy_message(), expected, "{error:?}");
        }
    }
}
