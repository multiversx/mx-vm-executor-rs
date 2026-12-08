use crate::executor_interface::{
    BreakpointValueLegacy, CacheArtifact, CacheArtifactBuf, CompilationOptionsLegacy,
    ForeignMessage, InstanceCacheError, InstanceConfig, InstanceCreationError,
    InstanceFromCacheError, InstanceLegacy, InstanceResetError, InstanceRuntimeError,
    InstanceSetupError, MAX_MEMORY_GROW_INSTRUCTIONS, MAX_MEMORY_PAGES, MemLength, MemPtr,
    VMHooksEarlyExit, VMHooksLegacy,
};
use crate::wasmer_export_rules::check_exported_function_names;
use crate::wasmer_helpers::export_error;
use crate::wasmer_module_prepass::{StackLimitPlan, binary_module, prepass_module};
use crate::wasmer_opcode_trace::OpcodeTracer;
use crate::wasmer_protected_globals::ProtectedGlobals;
use crate::wasmer_stack_limit::{StackLimit, reset_stack_counters};
use crate::{
    wasmer_breakpoints::*, wasmer_imports::generate_import_object, wasmer_metering::*,
    wasmer_opcode_control::OpcodeControl, wasmer_vm_hooks::VMHooksWrapper,
};
use log::trace;

use std::cell::RefCell;
use std::panic::AssertUnwindSafe;
use std::sync::Mutex;
use std::{rc::Rc, sync::Arc};
use wasmer::{CompilerConfig, Extern, Module, Store};
use wasmer::{ExternType, Features, Universal};
use wasmer::{Pages, Singlepass};

const MAX_MEMORY_PAGES_ALLOWED: Pages = Pages(MAX_MEMORY_PAGES);

pub struct WasmerInstance {
    pub(crate) wasmer_instance: wasmer::Instance,
    memory_name: String,
    early_exit_cell: RefCell<Option<VMHooksEarlyExit>>,

    /// The config the instance was compiled under (for a cached module: the one it was compiled
    /// under, which was checked to be the executor's config at load time).
    instance_config: Arc<InstanceConfig>,

    /// The executor's config, which may change after the instance is created. A warm instance
    /// may only be reused while it still equals `instance_config`, see `reset`.
    executor_instance_config: Arc<Mutex<InstanceConfig>>,
}

/// The features of the engine: the defaults of Singlepass (which has no multi-value), minus SIMD when `value_type_whitelist` is set.
/// Setting features replaces those defaults, so they are rebuilt here instead of using
/// `Features::default()`. The prepass already refuses `v128` everywhere, this makes the
/// validator refuse the SIMD opcodes as well.
fn engine_features(config: &InstanceConfig) -> Features {
    let mut features = Features::default();
    features.multi_value(false);
    if config.value_type_whitelist {
        features.simd(false);
    }
    features
}

impl WasmerInstance {
    pub fn try_new_instance(
        vm_hooks: Rc<dyn VMHooksLegacy>,
        instance_config: Arc<Mutex<InstanceConfig>>,
        wasm_bytes: &[u8],
        compilation_options: &CompilationOptionsLegacy,
    ) -> Result<Self, InstanceCreationError> {
        // Check the binary format, the opcode whitelist, the start function and the reference
        // types in signatures on the raw bytes, in one pass: Singlepass can panic compiling some of what they
        // reject, so this must run before compilation.
        // The same pass computes the frame weights when the stack model is on.
        let config = snapshot_instance_config(&instance_config)?;
        // Empty code is refused first: no check below has anything to say about it. Without
        // `centralized_errors`, the host refuses it before calling the executor.
        if config.centralized_errors && wasm_bytes.is_empty() {
            trace!("Smart contract code is empty, rejecting");
            return Err(InstanceCreationError::EmptyCode);
        }
        // Text is refused or assembled first (`disallow_text_format`): from here on, the bytes are
        // a binary module, the one that is checked and compiled.
        let wasm_bytes = binary_module(wasm_bytes, &config)?;
        if !config.centralized_errors {
            validate_before_prepass(&wasm_bytes, &config)?;
        }
        let prepass = prepass_module(&wasm_bytes, &config)?;

        // Use Singlepass compiler with the default settings
        let mut compiler = Singlepass::default();

        // Push middlewares
        push_middlewares(
            &mut compiler,
            compilation_options,
            config.clone(),
            prepass.stack_limit,
        );

        // Create the store
        let store = Store::new(
            &Universal::new(compiler)
                .features(engine_features(&config))
                .engine(),
        );

        // `from_binary`, not `new`: no format conversion, the bytes compiled are the bytes the
        // prepass checked.
        trace!("Compiling module ...");
        let module = compile_module(&store, &wasm_bytes, &config)?;

        Ok(Self::instantiate(
            &store,
            &module,
            vm_hooks,
            compilation_options,
            config,
            instance_config,
        )?)
    }

    pub fn try_new_instance_from_cache(
        vm_hooks: Rc<dyn VMHooksLegacy>,
        instance_config: Arc<Mutex<InstanceConfig>>,
        cache_artifact: &CacheArtifact,
        compilation_options: &CompilationOptionsLegacy,
    ) -> Result<Self, InstanceFromCacheError> {
        // No middlewares: the module is already compiled, with the ones it was compiled with.
        // The engine needs a compiler only to exist.
        let compiler = Singlepass::default();

        let config = snapshot_instance_config(&instance_config)?;

        // Create the store
        let store = Store::new(
            &Universal::new(compiler)
                .features(engine_features(&config))
                .engine(),
        );

        // The module has been through the checks of the config it was compiled under (see
        // `wasmer_module_prepass`), and its costs are compiled in. It is only valid under that same
        // config, which the cache header records: refuse it under any other.
        trace!("Deserializing module ...");
        let module = cache_artifact
            .with_module_for(&config, |module_bytes| {
                // SAFETY: whoever made the `CacheArtifact` vouched for it.
                unsafe { Module::deserialize(&store, module_bytes) }
            })?
            .map_err(|err| InstanceFromCacheError::CacheDeserialize(ForeignMessage::new(err)))?;

        Ok(Self::instantiate(
            &store,
            &module,
            vm_hooks,
            compilation_options,
            config,
            instance_config,
        )?)
    }

    /// The steps shared by both ways of creating an instance: instantiation, then the checks on
    /// the instance.
    fn instantiate(
        store: &Store,
        module: &Module,
        vm_hooks: Rc<dyn VMHooksLegacy>,
        compilation_options: &CompilationOptionsLegacy,
        config: Arc<InstanceConfig>,
        instance_config: Arc<Mutex<InstanceConfig>>,
    ) -> Result<Self, InstanceSetupError> {
        // Create an empty import object.
        trace!("Generating imports ...");
        let vm_hooks_wrapper = VMHooksWrapper { vm_hooks };
        let import_object = generate_import_object(store, &vm_hooks_wrapper);

        trace!("Instantiating WasmerInstance ...");
        let wasmer_instance =
            wasmer::Instance::new(module, &import_object).map_err(instantiation_error)?;
        set_points_limit(&wasmer_instance, compilation_options.gas_limit)?;

        // Check that there is exactly one memory in the smart contract, no more, no less
        let memories = get_memories(&wasmer_instance);
        validate_memories(&memories)?;

        // At this point we know that there is exactly one memory
        let memory = memories[0].1;
        // Checks that the memory size is not greater than the maximum allowed
        validate_memory(memory)?;

        trace!("WasmerMemory size: {:#?}", memory.size());
        let memory_name = memories[0].0.clone();

        // Last, where the host used to verify the code: see `wasmer_export_rules`.
        check_exported_function_names(&wasmer_instance)?;

        Ok(WasmerInstance {
            wasmer_instance,
            memory_name,
            early_exit_cell: RefCell::new(None),
            instance_config: config,
            executor_instance_config: instance_config,
        })
    }

    /// Fails when the executor's config is no longer the one the instance was compiled under.
    fn check_instance_config_unchanged(&self) -> Result<(), InstanceResetError> {
        let executor_config = self
            .executor_instance_config
            .lock()
            .map_err(|_| InstanceResetError::InstanceConfigReadLock)?;
        if *executor_config != *self.instance_config {
            return Err(InstanceResetError::InstanceConfigChanged);
        }
        Ok(())
    }

    fn get_memory_ref(&self) -> Result<&wasmer::Memory, InstanceRuntimeError> {
        self.wasmer_instance
            .exports
            .get_memory(&self.memory_name)
            .map_err(|err| export_error(err).into())
    }

    pub fn set_early_exit(&self, early_exit: VMHooksEarlyExit) {
        *self.early_exit_cell.borrow_mut() = Some(early_exit);
    }

    pub fn take_early_exit(&self) -> Option<VMHooksEarlyExit> {
        self.early_exit_cell.take()
    }

    /// The names of all the functions the module imports (the VM hooks it uses).
    pub fn get_imported_function_names(&self) -> Vec<String> {
        self.wasmer_instance
            .module()
            .imports()
            .filter(|import| matches!(import.ty(), ExternType::Function(_)))
            .map(|import| import.name().to_string())
            .collect()
    }
}

fn get_memories(wasmer_instance: &wasmer::Instance) -> Vec<(&String, &wasmer::Memory)> {
    wasmer_instance
        .exports
        .iter()
        .memories()
        .collect::<Vec<_>>()
}

/// Copies the executor's current config. The instance is compiled from, and keeps, this copy, so
/// that what it records is exactly what it was compiled with.
/// `Module::from_binary`, with the error of `centralized_errors`: whatever the compiler says, or
/// a panic of it (Singlepass compiles the functions in parallel: which error, or which panic, comes
/// back depends on the threads), the module is refused with [`COMPILATION_FAILED`].
fn compile_module(
    store: &Store,
    wasm_bytes: &[u8],
    config: &InstanceConfig,
) -> Result<Module, InstanceCreationError> {
    if !config.centralized_errors {
        return Module::from_binary(store, wasm_bytes)
            .map_err(|err| InstanceCreationError::Compilation(ForeignMessage::new(err)));
    }
    match std::panic::catch_unwind(AssertUnwindSafe(|| Module::from_binary(store, wasm_bytes))) {
        Ok(Ok(module)) => Ok(module),
        Ok(Err(error)) => {
            trace!("Compilation failed ({error}), rejecting");
            Err(InstanceCreationError::CompilationFailed)
        }
        Err(_) => {
            trace!("Compilation panicked, rejecting");
            Err(InstanceCreationError::CompilationFailed)
        }
    }
}

/// The validation of the compiler, before the prepass, without `centralized_errors` (the legacy
/// behaviour): the released VM had no prepass, and the validator was the first to refuse an
/// invalid module, with its own error. The error is the one `Module::from_binary` returns for the
/// same module, which validates it the same way before compiling it.
fn validate_before_prepass(
    wasm_bytes: &[u8],
    config: &InstanceConfig,
) -> Result<(), InstanceCreationError> {
    // Validation does not depend on the middlewares, only on the features of the engine.
    let store = Store::new(
        &Universal::new(Singlepass::default())
            .features(engine_features(config))
            .engine(),
    );
    Module::validate(&store, wasm_bytes).map_err(|err| {
        trace!("Smart contract does not validate ({err}), rejecting");
        InstanceCreationError::Compilation(ForeignMessage::new(err))
    })
}

/// The error of a failed instantiation: the link errors of imports are told apart, the message
/// is Wasmer's in every case.
fn instantiation_error(error: wasmer::InstantiationError) -> InstanceSetupError {
    use wasmer::{InstantiationError, LinkError};
    use wasmer_engine::ImportError;
    let message = ForeignMessage::new(&error);
    match error {
        InstantiationError::Link(LinkError::Import(_, _, ImportError::UnknownImport(_))) => {
            InstanceSetupError::UnknownImport(message)
        }
        InstantiationError::Link(LinkError::Import(_, _, ImportError::IncompatibleType(..))) => {
            InstanceSetupError::IncompatibleImport(message)
        }
        _ => InstanceSetupError::Instantiation(message),
    }
}

fn snapshot_instance_config(
    instance_config: &Mutex<InstanceConfig>,
) -> Result<Arc<InstanceConfig>, InstanceSetupError> {
    let config = instance_config
        .lock()
        .map_err(|_| InstanceSetupError::InstanceConfigReadLock)?;
    Ok(Arc::new(config.clone()))
}

fn validate_memories(memories: &[(&String, &wasmer::Memory)]) -> Result<(), InstanceSetupError> {
    if memories.is_empty() {
        return Err(InstanceSetupError::NoMemory);
    }
    if memories.len() > 1 {
        return Err(InstanceSetupError::MultipleMemories);
    }

    Ok(())
}

fn validate_memory(memory: &wasmer::Memory) -> Result<(), InstanceSetupError> {
    let memory_type = memory.ty();
    let max_memory_pages = memory_type.maximum.unwrap_or(memory_type.minimum);

    if max_memory_pages > MAX_MEMORY_PAGES_ALLOWED {
        trace!(
            "Memory size exceeds maximum allowed: {:#?} > {:#?}",
            max_memory_pages, MAX_MEMORY_PAGES_ALLOWED
        );
        return Err(InstanceSetupError::MemoryTooLarge);
    }

    Ok(())
}

fn push_middlewares(
    compiler: &mut Singlepass,
    compilation_options: &CompilationOptionsLegacy,
    instance_config: Arc<InstanceConfig>,
    module_stack: StackLimitPlan,
) {
    // Create breakpoints middleware
    let breakpoints_middleware = Arc::new(Breakpoints::new());

    // Create opcode_control middleware
    let opcode_control_middleware = Arc::new(OpcodeControl::new(
        MAX_MEMORY_GROW_INSTRUCTIONS,
        instance_config.max_memory_grow as usize,
        instance_config.max_memory_grow_delta as usize,
        breakpoints_middleware.clone(),
    ));

    // Create metering middleware
    let metering_middleware = Arc::new(Metering::new(
        compilation_options.gas_limit,
        instance_config.unmetered_locals as usize,
        instance_config,
        breakpoints_middleware.clone(),
    ));

    // Create stack limit middleware
    let stack_limit_middleware = Arc::new(StackLimit::new(
        module_stack,
        breakpoints_middleware.clone(),
    ));

    // Create protected_globals middleware
    let protected_globals_middleware = Arc::new(ProtectedGlobals::new(vec![
        breakpoints_middleware.clone(),
        metering_middleware.clone(),
        stack_limit_middleware.clone(),
    ]));

    trace!("Adding protected_globals middleware ...");
    compiler.push_middleware(protected_globals_middleware);
    trace!("Adding metering middleware ...");
    compiler.push_middleware(metering_middleware);
    // after metering, so that the injected operators are not charged, and before the
    // breakpoints middleware, which turns its breakpoint values into traps
    trace!("Adding stack limit middleware ...");
    compiler.push_middleware(stack_limit_middleware);
    trace!("Adding opcode_control middleware ...");
    compiler.push_middleware(opcode_control_middleware);
    trace!("Adding breakpoints middleware ...");
    compiler.push_middleware(breakpoints_middleware);

    if compilation_options.opcode_trace {
        // Create opcode_tracer middleware
        let opcode_tracer_middleware = Arc::new(OpcodeTracer::new());
        trace!("Adding opcode_tracer middleware ...");
        compiler.push_middleware(opcode_tracer_middleware);
    }
}

impl InstanceLegacy for WasmerInstance {
    fn call(&self, func_name: &str) -> Result<(), InstanceRuntimeError> {
        trace!("Rust instance call: {func_name}");

        let func = self
            .wasmer_instance
            .exports
            .get_function(func_name)
            .map_err(|_| InstanceRuntimeError::FunctionNotFound)?;

        // a trap does not unwind the stack counters: every entry starts from zero
        reset_stack_counters(
            &self.wasmer_instance,
            self.instance_config.stack_model_version,
        )?;

        match func.call(&[]) {
            Ok(_) => {
                trace!("Call succeeded: {func_name}");
                Ok(())
            }
            Err(err) => {
                trace!("Call failed: {func_name} - {err}");
                Err(InstanceRuntimeError::CallFailed(ForeignMessage::new(err)))
            }
        }
    }

    fn check_signatures(&self) -> bool {
        for (_, export) in self.wasmer_instance.exports.iter() {
            if let Extern::Function(endpoint) = export {
                if endpoint.param_arity() > 0 {
                    return false;
                }
                if endpoint.result_arity() > 0 {
                    return false;
                }
            }
        }

        true
    }

    fn has_function(&self, func_name: &str) -> bool {
        self.wasmer_instance.exports.get_function(func_name).is_ok()
    }

    fn has_imported_function(&self, func_name: &str) -> bool {
        for import in self.wasmer_instance.module().imports() {
            if is_imported_function(&import, func_name) {
                return true;
            }
        }

        false
    }

    fn get_exported_function_names(&self) -> Vec<String> {
        self.wasmer_instance
            .exports
            .iter()
            .filter_map(|(name, export)| match export {
                Extern::Function(_) => Some(name),
                _ => None,
            })
            .cloned()
            .collect()
    }

    fn set_points_limit(&self, limit: u64) -> Result<(), InstanceRuntimeError> {
        Ok(set_points_limit(&self.wasmer_instance, limit)?)
    }

    fn set_points_used(&self, points: u64) -> Result<(), InstanceRuntimeError> {
        Ok(set_points_used(&self.wasmer_instance, points)?)
    }

    fn get_points_used(&self) -> Result<u64, InstanceRuntimeError> {
        Ok(get_points_used(&self.wasmer_instance)?)
    }

    fn memory_length(&self) -> Result<u64, InstanceRuntimeError> {
        Ok(self.get_memory_ref()?.data_size())
    }

    fn memory_ptr(&self) -> Result<*mut u8, InstanceRuntimeError> {
        Ok(self.get_memory_ref()?.data_ptr())
    }

    fn memory_load(
        &self,
        mem_ptr: MemPtr,
        mem_length: MemLength,
    ) -> Result<&[u8], InstanceRuntimeError> {
        let memory = self.get_memory_ref()?;
        unsafe {
            let mem_data = memory.data_unchecked();
            let start = mem_ptr as usize;
            let end = (mem_ptr + mem_length) as usize;
            Ok(&mem_data[start..end])
        }
    }

    fn memory_store(&self, mem_ptr: MemPtr, data: &[u8]) -> Result<(), InstanceRuntimeError> {
        let memory = self.get_memory_ref()?;
        unsafe {
            let mem_data = memory.data_unchecked_mut();
            mem_data[mem_ptr as usize..mem_ptr as usize + data.len()].copy_from_slice(data);
        }
        Ok(())
    }

    fn memory_grow(&self, by_num_pages: u32) -> Result<u32, InstanceRuntimeError> {
        let memory = self.get_memory_ref()?;
        let pages = memory
            .grow(wasmer::Pages(by_num_pages))
            .map_err(|err| InstanceRuntimeError::MemoryGrow(ForeignMessage::new(err)))?;
        Ok(pages.0)
    }

    fn set_breakpoint_value(
        &self,
        value: BreakpointValueLegacy,
    ) -> Result<(), InstanceRuntimeError> {
        Ok(set_breakpoint_value(&self.wasmer_instance, value.as_u64())?)
    }

    fn get_breakpoint_value(&self) -> Result<BreakpointValueLegacy, InstanceRuntimeError> {
        get_breakpoint_value(&self.wasmer_instance)?.try_into()
    }

    /// Resets the instance for reuse (a warm instance), provided the executor's config is still
    /// the one the instance was compiled under. Otherwise it fails and the instance must be
    /// dropped: the host then creates a new one, under the current config.
    fn reset(&self) -> Result<(), InstanceResetError> {
        self.check_instance_config_unchanged()?;
        self.wasmer_instance
            .reset()
            .map_err(|message| InstanceResetError::Failed(ForeignMessage(message)))
    }

    /// Serializes the module, prefixed by the config it was compiled under, see
    /// [`CacheArtifact`].
    fn cache(&self) -> Result<CacheArtifactBuf, InstanceCacheError> {
        let module_bytes = self
            .wasmer_instance
            .module()
            .serialize()
            .map_err(|err| InstanceCacheError::Serialize(ForeignMessage::new(err)))?;
        // SAFETY: just serialized, from a module compiled under this config.
        Ok(
            unsafe {
                CacheArtifactBuf::from_module_unchecked(&self.instance_config, &module_bytes)
            },
        )
    }
}

fn is_imported_function(import: &wasmer::ImportType, func_name: &str) -> bool {
    matches!(import.ty(), ExternType::Function(_)) && import.name() == func_name
}
