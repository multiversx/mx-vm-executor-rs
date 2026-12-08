use std::sync::Arc;

use crate::{
    CacheArtifact, Executor, Instance, InstanceConfig, InstanceCreationError,
    InstanceFromCacheError,
};

/// The executor of a context that has none: a placeholder for hosts that must hold an executor
/// but must never use it. Every request for an instance fails, with
/// [`InstanceCreationError::NoExecutor`] or [`InstanceFromCacheError::NoExecutor`], named after
/// this type.
///
/// Some hosts build a context that holds an executor without running any contract. Examples
/// are a dummy transaction context for calling contract code directly, as plain Rust, or one
/// for reading state. Such a context still needs a value of the type, and this is it.
///
/// Being called means the host is broken: a context that was built never to run a contract
/// tried to run one. The error says so, with its own code, so that it is not confused with a
/// real failure of a contract.
///
/// It is not a fallback for a contract that cannot be found. For that, return
/// [`InstanceCreationError::ContractNotAvailable`], which a host that composes several
/// executors matches on to try the next one. `NoExecutor` is a different variant precisely so
/// that such a host stops at it instead.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoExecutor;

impl Executor for NoExecutor {
    /// Fails with [`InstanceCreationError::NoExecutor`].
    fn new_instance(
        &self,
        _wasm_bytes: &[u8],
        _instance_config: Arc<InstanceConfig>,
    ) -> Result<Box<dyn Instance>, InstanceCreationError> {
        Err(InstanceCreationError::NoExecutor)
    }

    /// Fails with [`InstanceFromCacheError::NoExecutor`].
    fn new_instance_from_cache(
        &self,
        _artifact: &CacheArtifact,
        _instance_config: Arc<InstanceConfig>,
    ) -> Result<Box<dyn Instance>, InstanceFromCacheError> {
        Err(InstanceFromCacheError::NoExecutor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_instance_fails() {
        let result = NoExecutor.new_instance(b"", Arc::default());
        assert!(matches!(result, Err(InstanceCreationError::NoExecutor)));
    }

    #[test]
    fn new_instance_from_cache_fails() {
        // SAFETY: never loaded.
        let artifact = unsafe { CacheArtifact::from_bytes_unchecked(b"") };
        let result = NoExecutor.new_instance_from_cache(artifact, Arc::default());
        assert!(matches!(result, Err(InstanceFromCacheError::NoExecutor)));
    }
}
