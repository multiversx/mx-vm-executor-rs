use crate::WasmerInstance;
use crate::executor_interface::{
    InstanceLegacy, InstanceRuntimeError, InstanceState, MemLength, MemPtr, VMHooksEarlyExit,
    checked_load_range, checked_store_range,
};

use std::rc::{Rc, Weak};

/// What a VM hook sees of the Wasmer 2.2 instance it was called from: memory and gas.
///
/// The legacy instance slices its memory without checking the range, so every range is checked
/// here before it gets there.
///
/// Holds a `Weak`, not an `Rc`: the state lives in the instance's own import object, and an
/// `Rc` there would keep the instance alive forever. Cloned per hook call, which is cheap.
#[derive(Clone)]
pub struct WasmerProdInstanceState {
    inner_instance_ref: Weak<WasmerInstance>,
}

impl WasmerProdInstanceState {
    /// The state of the instance behind `inner_instance_ref`.
    pub fn new(inner_instance_ref: Weak<WasmerInstance>) -> Self {
        WasmerProdInstanceState { inner_instance_ref }
    }

    fn instance_rc(&self) -> Result<Rc<WasmerInstance>, InstanceRuntimeError> {
        self.inner_instance_ref
            .upgrade()
            .ok_or(InstanceRuntimeError::InstanceDropped)
    }
}

impl InstanceState for WasmerProdInstanceState {
    fn get_points_used(&mut self) -> Result<u64, InstanceRuntimeError> {
        self.instance_rc()?.get_points_used()
    }

    fn set_points_used(&mut self, points: u64) -> Result<(), InstanceRuntimeError> {
        self.instance_rc()?.set_points_used(points)
    }

    fn memory_length(&self) -> Result<u64, InstanceRuntimeError> {
        self.instance_rc()?.memory_length()
    }

    fn memory_grow(&mut self, by_num_pages: u32) -> Result<u32, InstanceRuntimeError> {
        self.instance_rc()?.memory_grow(by_num_pages)
    }

    fn memory_load_to_slice(
        &self,
        mem_ptr: MemPtr,
        dest: &mut [u8],
    ) -> Result<(), InstanceRuntimeError> {
        let instance_rc = self.instance_rc()?;
        let (start, end) = checked_load_range(
            mem_ptr,
            dest.len() as MemLength,
            instance_rc.memory_length()?,
        )?;
        let slice = instance_rc.memory_load(start as MemPtr, (end - start) as MemLength)?;
        dest.copy_from_slice(slice);
        Ok(())
    }

    fn memory_load_owned(
        &self,
        mem_ptr: MemPtr,
        mem_length: MemLength,
    ) -> Result<Vec<u8>, InstanceRuntimeError> {
        let instance_rc = self.instance_rc()?;
        let (start, end) = checked_load_range(mem_ptr, mem_length, instance_rc.memory_length()?)?;
        let slice = instance_rc.memory_load(start as MemPtr, (end - start) as MemLength)?;
        Ok(slice.to_vec())
    }

    fn memory_store(&self, mem_ptr: MemPtr, data: &[u8]) -> Result<(), InstanceRuntimeError> {
        let instance_rc = self.instance_rc()?;
        let (start, _) = checked_store_range(mem_ptr, data.len(), instance_rc.memory_length()?)?;
        instance_rc.memory_store(start as MemPtr, data)
    }

    /// The only backend that implements this: 2.2 is where legacy hooks run.
    fn handle_early_exit_legacy(
        &mut self,
        early_exit: VMHooksEarlyExit,
    ) -> Result<(), InstanceRuntimeError> {
        let instance_rc = self.instance_rc()?;

        // Trip the breakpoint global first: under 2.2 that is the mechanical halt, and it is
        // what stops the contract after the current instruction.
        instance_rc.set_breakpoint_value(early_exit.breakpoint_legacy())?;

        // Then stash the exit, for the error handler to pick up once the call unwinds.
        instance_rc.set_early_exit(early_exit);

        Ok(())
    }
}
