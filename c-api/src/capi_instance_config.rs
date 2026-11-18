//! FFI-safe mirror of `InstanceConfig`.

use multiversx_chain_vm_executor::{InstanceConfig, OpcodeVersion};

use crate::capi_opcode_cost::vm_exec_opcode_cost_t;

/// FFI-safe mirror of `InstanceConfig`.
///
/// This is a distinct type rather than a cast of `InstanceConfig` itself, so
/// that the general-purpose struct is free to change shape without touching
/// the C ABI, and vice versa. New fields must be appended at the end.
///
/// The opcode version is passed as its numeric code, see
/// [`OpcodeVersion::from_i32`], since a Rust enum has no stable C
/// representation for out-of-range values.
#[allow(non_camel_case_types)]
#[repr(C)]
pub struct vm_exec_instance_config_t {
    pub opcode_cost: vm_exec_opcode_cost_t,
    pub opcode_version: i32,
    pub disallow_start_function: bool,
    pub disallow_ref_params: bool,
}

impl vm_exec_instance_config_t {
    pub(crate) fn to_instance_config(&self) -> Result<InstanceConfig, String> {
        let Some(opcode_version) = OpcodeVersion::from_i32(self.opcode_version) else {
            return Err(format!(
                "invalid opcode version code: {}",
                self.opcode_version
            ));
        };

        Ok(InstanceConfig {
            opcode_version,
            opcode_cost: self.opcode_cost.to_opcode_cost(),
            disallow_start_function: self.disallow_start_function,
            disallow_ref_params: self.disallow_ref_params,
        })
    }
}
