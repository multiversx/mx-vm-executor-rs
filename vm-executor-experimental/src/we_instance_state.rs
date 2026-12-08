use crate::ExperimentalInstanceInner;
use crate::middlewares::{get_points_used, set_points_used};
use multiversx_chain_vm_executor::{
    ForeignMessage, InstanceRuntimeError, InstanceState, MemLength, MemPtr, MemoryError,
    checked_load_range, checked_store_range,
};

use std::rc::Rc;
use std::rc::Weak;
use wasmer::{MemoryAccessError, MemoryView, Pages, StoreMut};

/// A read or write that Wasmer refused, on a range already checked against the memory size.
/// Wasmer checks the same bounds, so this does not happen; if it did, the range would be past
/// the end of the memory.
fn memory_access_error(_: MemoryAccessError) -> InstanceRuntimeError {
    InstanceRuntimeError::Memory(MemoryError::BadBoundsUpper)
}

/// What a VM hook sees of the Wasmer 7 instance it was called from: memory and gas.
///
/// Built per hook call, around the store the call is running in; it cannot outlive the call.
pub struct ExperimentalInstanceState<'s> {
    /// The instance. A `Weak`, because the state is reached from the instance's own import
    /// object, and an `Rc` there would keep the instance alive forever.
    pub wasmer_inner: Weak<ExperimentalInstanceInner>,

    /// The store, lent by Wasmer for the duration of the hook call. Every access to memory and
    /// globals goes through it.
    pub store_mut: &'s mut StoreMut<'s>,
}

impl ExperimentalInstanceState<'_> {
    fn get_memory_view(&self) -> Result<MemoryView<'_>, InstanceRuntimeError> {
        let wasmer_inner = self.get_wasmer_inner()?;
        let memory = wasmer_inner.get_memory_ref()?;

        // The view borrows the store, not `wasmer_inner`, which is why it outlives the `Rc`
        // obtained above. The memory itself is owned by the instance, kept alive by the
        // caller for the duration of the host call.
        Ok(memory.view(&self.store_mut))
    }

    fn memory_size(&self) -> Result<u64, InstanceRuntimeError> {
        Ok(self.get_memory_view()?.data_size())
    }

    fn get_wasmer_inner(&self) -> Result<Rc<ExperimentalInstanceInner>, InstanceRuntimeError> {
        self.wasmer_inner
            .upgrade()
            .ok_or(InstanceRuntimeError::InstanceDropped)
    }
}

impl InstanceState for ExperimentalInstanceState<'_> {
    fn get_points_used(&mut self) -> Result<u64, InstanceRuntimeError> {
        let wasmer_inner = self.get_wasmer_inner()?;
        let points_used = get_points_used(&wasmer_inner.wasmer_instance, &mut self.store_mut)?;
        Ok(points_used)
    }

    fn set_points_used(&mut self, points: u64) -> Result<(), InstanceRuntimeError> {
        let wasmer_inner = self.get_wasmer_inner()?;
        set_points_used(&wasmer_inner.wasmer_instance, &mut self.store_mut, points)?;
        Ok(())
    }

    fn memory_length(&self) -> Result<u64, InstanceRuntimeError> {
        self.memory_size()
    }

    fn memory_grow(&mut self, by_num_pages: u32) -> Result<u32, InstanceRuntimeError> {
        let wasmer_inner = self.get_wasmer_inner()?;
        let memory = wasmer_inner.get_memory_ref()?;
        let pages = memory
            .grow(&mut self.store_mut, Pages(by_num_pages))
            .map_err(|err| InstanceRuntimeError::MemoryGrow(ForeignMessage::new(err)))?;
        Ok(pages.0)
    }

    fn memory_load_to_slice(
        &self,
        mem_ptr: MemPtr,
        dest: &mut [u8],
    ) -> Result<(), InstanceRuntimeError> {
        let memory_view = self.get_memory_view()?;
        let (start, _) =
            checked_load_range(mem_ptr, dest.len() as MemLength, memory_view.data_size())?;
        memory_view
            .read(start as u64, dest)
            .map_err(memory_access_error)?;
        Ok(())
    }

    /// Copies data to new owned buffer.
    fn memory_load_owned(
        &self,
        mem_ptr: MemPtr,
        mem_length: MemLength,
    ) -> Result<Vec<u8>, InstanceRuntimeError> {
        let memory_view = self.get_memory_view()?;
        let (start, end) = checked_load_range(mem_ptr, mem_length, memory_view.data_size())?;
        let len = end - start;
        let mut result = Vec::with_capacity(len);
        memory_view
            .read_uninit(start as u64, result.spare_capacity_mut())
            .map_err(memory_access_error)?;
        unsafe {
            result.set_len(len);
        }
        Ok(result)
    }

    fn memory_store(&self, offset: MemPtr, data: &[u8]) -> Result<(), InstanceRuntimeError> {
        let memory_view = self.get_memory_view()?;
        let (start, _) = checked_store_range(offset, data.len(), memory_view.data_size())?;
        memory_view
            .write(start as u64, data)
            .map_err(memory_access_error)?;
        Ok(())
    }
}
