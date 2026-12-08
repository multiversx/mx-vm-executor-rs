use std::sync::Arc;

use crate::{
    CacheArtifact, Instance, InstanceConfig, InstanceCreationError, InstanceFromCacheError,
};

/// Creates instances, and nothing else.
///
/// An executor is a factory and an instance-type selector. It holds only what is constant
/// across every instance it will ever make: the [`crate::ExecutorRuntime`] behind it, and
/// debugging aids such as the opcode tracer (see [`crate::ExecutorFactoryArgs`]). Everything
/// that is execution logic — the opcode costs, the memory limits — arrives per instance, in
/// the [`InstanceConfig`]; what varies per call arrives in [`crate::CallOptions`].
///
/// There are no setters. A host that needs a different config passes a different config; a
/// host that needs a different runtime builds a different executor.
pub trait Executor {
    /// Compiles `wasm_bytes` and instantiates it under `instance_config`.
    ///
    /// The config is shared rather than owned: the cost table is some hundreds of bytes and
    /// every instance under one gas schedule uses the same one, so the host builds it once and
    /// the instance keeps this handle.
    fn new_instance(
        &self,
        wasm_bytes: &[u8],
        instance_config: Arc<InstanceConfig>,
    ) -> Result<Box<dyn Instance>, InstanceCreationError>;

    /// Instantiates a module serialized by [`Instance::cache`].
    ///
    /// `instance_config` must be the one the module was compiled under: the instrumentation is
    /// part of the compiled artifact.
    ///
    /// Safe, because the artifact is: whoever turned plain bytes into a [`CacheArtifact`]
    /// vouched for them (see there). The backends load it without validating it.
    fn new_instance_from_cache(
        &self,
        cache_artifact: &CacheArtifact,
        instance_config: Arc<InstanceConfig>,
    ) -> Result<Box<dyn Instance>, InstanceFromCacheError>;
}
