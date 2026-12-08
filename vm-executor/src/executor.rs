use crate::{
    CacheArtifact, CompilationOptionsLegacy, ExecutorInitError, InstanceConfig,
    InstanceCreationError, InstanceFromCacheError, InstanceLegacy,
};

use std::ffi::c_void;

pub trait ExecutorLegacy {
    /// Sets the data that can be hold by an instance context.
    fn set_vm_hooks_ptr(&mut self, vm_hooks_ptr: *mut c_void) -> Result<(), ExecutorInitError>;

    /// Sets the configuration applied to every instance created from now on:
    /// opcode version, opcode costs and start function policy.
    fn set_instance_config(
        &mut self,
        instance_config: InstanceConfig,
    ) -> Result<(), ExecutorInitError>;

    /// Creates a new VM executor instance.
    fn new_instance(
        &self,
        wasm_bytes: &[u8],
        compilation_options: &CompilationOptionsLegacy,
    ) -> Result<Box<dyn InstanceLegacy>, InstanceCreationError>;

    /// Creates a new VM executor instance from cache, under the current instance config, which
    /// must be the one the artifact was compiled under.
    fn new_instance_from_cache(
        &self,
        cache_artifact: &CacheArtifact,
        compilation_options: &CompilationOptionsLegacy,
    ) -> Result<Box<dyn InstanceLegacy>, InstanceFromCacheError>;
}
