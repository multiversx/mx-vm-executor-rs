use crate::WasmerInstance;
use crate::executor_interface::{
    CompilationOptionsLegacy, Executor, ExecutorError, ExecutorRuntime, Instance, InstanceConfig,
    VMHooksLegacy, VMHooksLegacyAdapter, check_missing_wasm,
};
use rc_new_cyclic_fallible::rc_new_cyclic_fallible;
use std::{
    fmt,
    rc::Rc,
    sync::{Arc, Mutex},
};

use super::{WasmerExecutorError, WasmerProdInstance, WasmerProdInstanceState};

/// Executor implementation that produces wasmer instances with correctly injected VM hooks from runtime.
pub struct WasmerProdExecutor {
    runtime: Arc<dyn ExecutorRuntime>,
    opcode_trace: bool,
}

impl fmt::Debug for WasmerProdExecutor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WasmerProdExecutor").finish()
    }
}

impl WasmerProdExecutor {
    /// An executor whose instances reach the host through `runtime`. No opcode tracer, unless
    /// [`Self::with_opcode_trace`] is called.
    pub fn new(runtime: Arc<dyn ExecutorRuntime>) -> Self {
        WasmerProdExecutor {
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

    /// The legacy instance takes its tracer flag and an initial gas limit at creation. The gas
    /// limit is a placeholder: under the new traits it is set by every
    /// [`Instance::call`](crate::executor_interface::Instance::call), from its `CallOptions`.
    fn legacy_options(&self) -> CompilationOptionsLegacy {
        CompilationOptionsLegacy {
            gas_limit: 0,
            opcode_trace: self.opcode_trace,
        }
    }

    /// Builds an instance from either source.
    ///
    /// The two paths differ only in how the `WasmerInstance` is constructed — compile, or
    /// deserialize — and everything around that is identical: the cyclic hook wiring and the
    /// wrapper. So `build` is the one thing passed in.
    fn new_instance_with(
        &self,
        build: impl FnOnce(Rc<dyn VMHooksLegacy>) -> Result<WasmerInstance, ExecutorError>,
    ) -> Result<Box<dyn Instance>, ExecutorError> {
        let inner_instance_ref = rc_new_cyclic_fallible(|weak| {
            // The legacy import object wants a hooks object for the instance's life, while
            // the runtime lends hooks per call; the adapter is the join. The hooks an
            // instance calls are therefore built fresh each time, around this instance's
            // state, so they serve whichever execution the host has current — never the one
            // that happened to be current when the instance was created.
            let vm_hooks = VMHooksLegacyAdapter::new(
                self.runtime.clone(),
                WasmerProdInstanceState::new(weak.clone()),
            );

            build(Rc::new(vm_hooks))
        })?;

        Ok(Box::new(WasmerProdInstance::new(inner_instance_ref)))
    }
}

/// The 2.2 instance wants the config behind a `Mutex`, which is how the legacy executor swaps
/// it under a live executor. Nothing mutates it here: the config arrives with each new
/// instance, so this is a private copy that no one else holds a handle to.
fn private_instance_config(instance_config: &InstanceConfig) -> Arc<Mutex<InstanceConfig>> {
    Arc::new(Mutex::new(instance_config.clone()))
}

impl Executor for WasmerProdExecutor {
    fn new_instance(
        &self,
        wasm_bytes: &[u8],
        instance_config: Arc<InstanceConfig>,
    ) -> Result<Box<dyn Instance>, ExecutorError> {
        check_missing_wasm(wasm_bytes)?;

        let instance_config = private_instance_config(&instance_config);
        let legacy = self.legacy_options();
        self.new_instance_with(|vm_hooks| {
            Ok(WasmerInstance::try_new_instance(
                vm_hooks,
                instance_config,
                wasm_bytes,
                &legacy,
            )?)
        })
    }

    /// Instantiates a previously serialized module.
    ///
    /// Same trust note as the Wasmer 7 backend: `Module::deserialize` maps executable code
    /// without validating it, so artifacts must come from a store the host trusts. Here they
    /// come from [`Instance::cache`] on this same library.
    fn new_instance_from_cache(
        &self,
        cache_bytes: &[u8],
        instance_config: Arc<InstanceConfig>,
    ) -> Result<Box<dyn Instance>, ExecutorError> {
        if cache_bytes.is_empty() {
            return Err(WasmerExecutorError::EmptyCacheArtifact.into());
        }

        let instance_config = private_instance_config(&instance_config);
        let legacy = self.legacy_options();
        self.new_instance_with(|vm_hooks| {
            Ok(WasmerInstance::try_new_instance_from_cache(
                vm_hooks,
                instance_config,
                cache_bytes,
                &legacy,
            )?)
        })
    }
}
