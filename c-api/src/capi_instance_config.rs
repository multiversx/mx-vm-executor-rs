//! FFI-safe mirror of `InstanceConfig`.

use multiversx_chain_vm_executor::{InstanceConfig, OpcodeVersion, StackModelVersion};

use crate::capi_gas_schedule::vm_exec_gas_schedule_t;

/// FFI-safe mirror of `InstanceConfig`.
///
/// This is a distinct type rather than a cast of `InstanceConfig` itself, so
/// that the general-purpose struct is free to change shape without touching
/// the C ABI, and vice versa. It has the same fields, in the same order.
///
/// The opcode version and the stack model version are passed as their numeric codes, see
/// [`OpcodeVersion::from_u32`] and [`StackModelVersion::from_u32`], since a Rust enum has no
/// stable C representation for out-of-range values.
#[allow(non_camel_case_types)]
#[repr(C)]
pub struct vm_exec_instance_config_t {
    pub opcode_version: u32,
    pub gas_schedule: vm_exec_gas_schedule_t,
    pub unmetered_locals: u32,
    pub local_allocate_cost: u32,
    pub max_memory_grow: u32,
    pub max_memory_grow_delta: u32,
    pub disallow_start_function: bool,
    pub disallow_ref_params: bool,
    pub stack_model_version: u32,
}

impl vm_exec_instance_config_t {
    pub(crate) fn to_instance_config(&self) -> Result<InstanceConfig, String> {
        let Some(opcode_version) = OpcodeVersion::from_u32(self.opcode_version) else {
            return Err(format!(
                "invalid opcode version code: {}",
                self.opcode_version
            ));
        };

        let Some(stack_model_version) = StackModelVersion::from_u32(self.stack_model_version)
        else {
            return Err(format!(
                "invalid stack model version code: {}",
                self.stack_model_version
            ));
        };

        Ok(InstanceConfig {
            opcode_version,
            gas_schedule: self.gas_schedule.to_gas_schedule(),
            unmetered_locals: self.unmetered_locals,
            local_allocate_cost: self.local_allocate_cost,
            max_memory_grow: self.max_memory_grow,
            max_memory_grow_delta: self.max_memory_grow_delta,
            disallow_start_function: self.disallow_start_function,
            disallow_ref_params: self.disallow_ref_params,
            stack_model_version,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{align_of, offset_of, size_of};

    /// The layout the Go side compiles against, through the header. The same numbers are checked
    /// there on the cgo type (`TestInstanceConfig_FFILayout` in `wasmer2/bridge2_test.go`), so a
    /// change on either side without the other fails a test.
    #[test]
    fn layout() {
        type C = vm_exec_instance_config_t;
        let gas_schedule = size_of::<vm_exec_gas_schedule_t>();
        assert_eq!(gas_schedule % 4, 0);
        assert_eq!(align_of::<C>(), 4);
        let offsets = [
            ("opcode_version", offset_of!(C, opcode_version), 0),
            ("gas_schedule", offset_of!(C, gas_schedule), 4),
            (
                "unmetered_locals",
                offset_of!(C, unmetered_locals),
                gas_schedule + 4,
            ),
            (
                "local_allocate_cost",
                offset_of!(C, local_allocate_cost),
                gas_schedule + 8,
            ),
            (
                "max_memory_grow",
                offset_of!(C, max_memory_grow),
                gas_schedule + 12,
            ),
            (
                "max_memory_grow_delta",
                offset_of!(C, max_memory_grow_delta),
                gas_schedule + 16,
            ),
            (
                "disallow_start_function",
                offset_of!(C, disallow_start_function),
                gas_schedule + 20,
            ),
            (
                "disallow_ref_params",
                offset_of!(C, disallow_ref_params),
                gas_schedule + 21,
            ),
            (
                "stack_model_version",
                offset_of!(C, stack_model_version),
                gas_schedule + 24,
            ),
        ];
        for (field, offset, expected) in offsets {
            assert_eq!(offset, expected, "offset of {field}");
        }
        assert_eq!(size_of::<C>(), gas_schedule + 28);
    }

    fn c_config() -> vm_exec_instance_config_t {
        vm_exec_instance_config_t {
            // all fields are u32: zero is a valid value
            gas_schedule: unsafe { std::mem::zeroed() },
            opcode_version: 1,
            disallow_start_function: true,
            disallow_ref_params: true,
            stack_model_version: 1,
            unmetered_locals: 2,
            local_allocate_cost: 6,
            max_memory_grow: 3,
            max_memory_grow_delta: 4,
        }
    }

    #[test]
    fn every_field_is_converted() {
        let mut c_config = c_config();
        c_config.gas_schedule.opcode_i32add = 5;
        let config = c_config.to_instance_config().unwrap();
        assert_eq!(config.opcode_version, OpcodeVersion::V1_1);
        assert!(config.disallow_start_function);
        assert!(config.disallow_ref_params);
        assert_eq!(config.stack_model_version, StackModelVersion::V1_0);
        assert_eq!(config.unmetered_locals, 2);
        assert_eq!(config.local_allocate_cost, 6);
        assert_eq!(config.max_memory_grow, 3);
        assert_eq!(config.max_memory_grow_delta, 4);
        assert_eq!(config.gas_schedule.opcode_i32add, 5);
    }

    #[test]
    fn unknown_version_codes_are_refused() {
        let mut config = c_config();
        config.opcode_version = 2;
        assert!(config.to_instance_config().is_err());
        let mut config = c_config();
        config.stack_model_version = 2;
        assert!(config.to_instance_config().is_err());
    }
}
