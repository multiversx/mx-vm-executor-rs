//! FFI-safe mirror of `InstanceConfig`.

use multiversx_chain_vm_executor::{InstanceConfig, OpcodeVersion, StackModelVersion};

use crate::capi_gas_schedule::vm_exec_gas_schedule_t;

/// FFI-safe mirror of `InstanceConfig`.
///
/// This is a distinct type rather than a cast of `InstanceConfig` itself, so
/// that the general-purpose struct is free to change shape without touching
/// the C ABI, and vice versa. New fields must be appended at the end.
///
/// The opcode version and the stack model version are passed as their numeric codes, see
/// [`OpcodeVersion::from_i32`] and [`StackModelVersion::from_i32`], since a Rust enum has no
/// stable C representation for out-of-range values.
#[allow(non_camel_case_types)]
#[repr(C)]
pub struct vm_exec_instance_config_t {
    pub gas_schedule: vm_exec_gas_schedule_t,
    pub opcode_version: i32,
    pub disallow_start_function: bool,
    pub disallow_ref_params: bool,
    pub stack_model_version: i32,
}

impl vm_exec_instance_config_t {
    pub(crate) fn to_instance_config(&self) -> Result<InstanceConfig, String> {
        let Some(opcode_version) = OpcodeVersion::from_i32(self.opcode_version) else {
            return Err(format!(
                "invalid opcode version code: {}",
                self.opcode_version
            ));
        };

        let Some(stack_model_version) = StackModelVersion::from_i32(self.stack_model_version)
        else {
            return Err(format!(
                "invalid stack model version code: {}",
                self.stack_model_version
            ));
        };

        Ok(InstanceConfig {
            opcode_version,
            gas_schedule: self.gas_schedule.to_gas_schedule(),
            disallow_start_function: self.disallow_start_function,
            disallow_ref_params: self.disallow_ref_params,
            stack_model_version,
        })
    }
}
