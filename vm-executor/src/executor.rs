use crate::{CompilationOptionsLegacy, InstanceConfig, InstanceLegacy, VMExecutorError};

use std::ffi::c_void;

pub trait ExecutorLegacy {
    /// Sets the data that can be hold by an instance context.
    fn set_vm_hooks_ptr(&mut self, vm_hooks_ptr: *mut c_void) -> Result<(), VMExecutorError>;

    /// Sets the configuration applied to every instance created from now on:
    /// opcode version, opcode costs and start function policy.
    fn set_instance_config(
        &mut self,
        instance_config: InstanceConfig,
    ) -> Result<(), VMExecutorError>;

    /// Creates a new VM executor instance.
    fn new_instance(
        &self,
        wasm_bytes: &[u8],
        compilation_options: &CompilationOptionsLegacy,
    ) -> Result<Box<dyn InstanceLegacy>, VMExecutorError>;

    /// Creates a new VM executor instance from cache.
    fn new_instance_from_cache(
        &self,
        cache_bytes: &[u8],
        compilation_options: &CompilationOptionsLegacy,
    ) -> Result<Box<dyn InstanceLegacy>, VMExecutorError>;
}
