use crate::WasmerInstance;
use crate::executor_interface::{
    CompilationOptionsLegacy, ExecutorError, ExecutorLegacy, InstanceConfig, InstanceLegacy,
    ServiceError, VMHooksLegacy,
};
use log::trace;
use std::cell::RefCell;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use wasmer_vm::platform_init;

pub fn force_sighandler_reinstall() {
    unsafe {
        platform_init();
    }
}

pub struct WasmerExecutorData {
    vm_hooks: Rc<dyn VMHooksLegacy>,
    instance_config: Arc<Mutex<InstanceConfig>>,
}

impl WasmerExecutorData {
    pub fn new(vm_hooks: Box<dyn VMHooksLegacy>) -> Self {
        Self {
            vm_hooks: Rc::from(vm_hooks),
            instance_config: Arc::new(Mutex::new(InstanceConfig::default())),
        }
    }

    fn set_vm_hooks_ptr(&mut self, vm_hooks_ptr: *mut c_void) -> Result<(), ExecutorError> {
        if let Some(vm_hooks) = Rc::get_mut(&mut self.vm_hooks) {
            vm_hooks.set_vm_hooks_ptr(vm_hooks_ptr);
            Ok(())
        } else {
            Err(Box::new(ServiceError::new(
                "WasmerExecutor already set vmhooks, further configuration not allowed",
            )))
        }
    }

    pub fn set_instance_config(
        &mut self,
        instance_config: InstanceConfig,
    ) -> Result<(), ExecutorError> {
        match self.instance_config.lock() {
            Ok(mut instance_config_ref) => {
                *instance_config_ref = instance_config;
                Ok(())
            }
            Err(err) => {
                trace!(
                    "Failed to acquire lock for setting instance config: {}",
                    err
                );
                Err(Box::new(ServiceError::new(
                    "Failed to acquire lock for setting instance config",
                )))
            }
        }
    }
}

pub struct WasmerExecutor {
    data: Rc<RefCell<WasmerExecutorData>>,
}

impl WasmerExecutor {
    pub fn new(vm_hooks: Box<dyn VMHooksLegacy>) -> Self {
        Self {
            data: Rc::new(RefCell::new(WasmerExecutorData::new(vm_hooks))),
        }
    }
}

impl ExecutorLegacy for WasmerExecutor {
    fn set_vm_hooks_ptr(&mut self, vm_hooks_ptr: *mut c_void) -> Result<(), ExecutorError> {
        trace!("Setting vmhooks ...");
        self.data.borrow_mut().set_vm_hooks_ptr(vm_hooks_ptr)
    }

    fn set_instance_config(
        &mut self,
        instance_config: InstanceConfig,
    ) -> Result<(), ExecutorError> {
        trace!("Setting instance config...");
        self.data.borrow_mut().set_instance_config(instance_config)
    }

    fn new_instance(
        &self,
        wasm_bytes: &[u8],
        compilation_options: &CompilationOptionsLegacy,
    ) -> Result<Box<dyn InstanceLegacy>, ExecutorError> {
        let data = self.data.borrow();
        let instance = WasmerInstance::try_new_instance(
            data.vm_hooks.clone(),
            data.instance_config.clone(),
            wasm_bytes,
            compilation_options,
        )?;
        Ok(Box::new(instance))
    }

    fn new_instance_from_cache(
        &self,
        cache_bytes: &[u8],
        compilation_options: &CompilationOptionsLegacy,
    ) -> Result<Box<dyn InstanceLegacy>, ExecutorError> {
        let data = self.data.borrow();
        let instance = WasmerInstance::try_new_instance_from_cache(
            data.vm_hooks.clone(),
            data.instance_config.clone(),
            cache_bytes,
            compilation_options,
        )?;
        Ok(Box::new(instance))
    }
}
