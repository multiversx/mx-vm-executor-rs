use crate::ExperimentalInstance;
use multiversx_chain_vm_executor::{
    CacheArtifact, Executor, ExecutorRuntime, Instance, InstanceConfig, InstanceCreationError,
    InstanceFromCacheError, check_missing_wasm,
};
use std::{fmt, sync::Arc};

/// Executor implementation that produces wasmer instances with correctly injected VM hooks from runtime.
pub struct ExperimentalExecutor {
    runtime: Arc<dyn ExecutorRuntime>,
    opcode_trace: bool,
}

impl fmt::Debug for ExperimentalExecutor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExperimentalExecutor").finish()
    }
}

impl ExperimentalExecutor {
    /// An executor whose instances reach the host through `runtime`. No opcode tracer, unless
    /// [`Self::with_opcode_trace`] is called.
    pub fn new(runtime: Arc<dyn ExecutorRuntime>) -> Self {
        ExperimentalExecutor {
            runtime,
            opcode_trace: false,
        }
    }

    /// Compiles every instance this executor makes with the opcode tracer middleware, which logs
    /// executed operators. Off by default. Debugging aid only; should be off in production.
    ///
    /// Instances loaded from cache are unaffected: the middlewares run at compile time, so an
    /// artifact traces if and only if the instance it was cached from did.
    pub fn with_opcode_trace(mut self, opcode_trace: bool) -> Self {
        self.opcode_trace = opcode_trace;
        self
    }
}

impl Executor for ExperimentalExecutor {
    fn new_instance(
        &self,
        wasm_bytes: &[u8],
        instance_config: Arc<InstanceConfig>,
    ) -> Result<Box<dyn Instance>, InstanceCreationError> {
        check_missing_wasm(wasm_bytes)?;

        let instance = ExperimentalInstance::try_new_instance_traced(
            self.runtime.clone(),
            wasm_bytes,
            instance_config,
            self.opcode_trace,
        )?;

        Ok(Box::new(instance))
    }

    fn new_instance_from_cache(
        &self,
        cache_artifact: &CacheArtifact,
        instance_config: Arc<InstanceConfig>,
    ) -> Result<Box<dyn Instance>, InstanceFromCacheError> {
        if cache_artifact.is_empty() {
            return Err(InstanceFromCacheError::CacheArtifactEmpty);
        }

        let instance = ExperimentalInstance::try_new_instance_from_cache(
            self.runtime.clone(),
            cache_artifact,
            instance_config,
        )?;

        Ok(Box::new(instance))
    }
}
