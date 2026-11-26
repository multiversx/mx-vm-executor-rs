//! FFI-safe mirror of `InstanceConfig`.

use multiversx_chain_vm_executor::{InstanceConfig, OpcodeVersion, StackModelVersion};

use crate::capi_opcode_cost::vm_exec_opcode_cost_t;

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
    pub opcode_cost: vm_exec_opcode_cost_t,
    pub meter_locals_per_function: bool,
    pub unmetered_locals: u32,
    pub local_allocate_cost: u32,
    pub max_memory_grow: u32,
    pub max_memory_grow_delta: u32,
    pub disallow_start_function: bool,
    pub disallow_ref_params: bool,
    pub disallow_v128_declarations: bool,
    pub disallow_float_declarations: bool,
    pub disallow_text_format: bool,
    pub stack_model_version: u32,
    pub centralized_errors: bool,
    pub disallow_non_function_imports: bool,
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
            opcode_cost: self.opcode_cost.to_opcode_cost(),
            meter_locals_per_function: self.meter_locals_per_function,
            unmetered_locals: self.unmetered_locals,
            local_allocate_cost: self.local_allocate_cost,
            max_memory_grow: self.max_memory_grow,
            max_memory_grow_delta: self.max_memory_grow_delta,
            disallow_start_function: self.disallow_start_function,
            disallow_ref_params: self.disallow_ref_params,
            disallow_v128_declarations: self.disallow_v128_declarations,
            disallow_float_declarations: self.disallow_float_declarations,
            disallow_text_format: self.disallow_text_format,
            stack_model_version,
            centralized_errors: self.centralized_errors,
            disallow_non_function_imports: self.disallow_non_function_imports,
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
        let opcode_cost = size_of::<vm_exec_opcode_cost_t>();
        assert_eq!(opcode_cost % 4, 0);
        assert_eq!(align_of::<C>(), 4);
        let offsets = [
            ("opcode_version", offset_of!(C, opcode_version), 0),
            ("opcode_cost", offset_of!(C, opcode_cost), 4),
            (
                "meter_locals_per_function",
                offset_of!(C, meter_locals_per_function),
                opcode_cost + 4,
            ),
            // 3 bytes of padding
            (
                "unmetered_locals",
                offset_of!(C, unmetered_locals),
                opcode_cost + 8,
            ),
            (
                "local_allocate_cost",
                offset_of!(C, local_allocate_cost),
                opcode_cost + 12,
            ),
            (
                "max_memory_grow",
                offset_of!(C, max_memory_grow),
                opcode_cost + 16,
            ),
            (
                "max_memory_grow_delta",
                offset_of!(C, max_memory_grow_delta),
                opcode_cost + 20,
            ),
            (
                "disallow_start_function",
                offset_of!(C, disallow_start_function),
                opcode_cost + 24,
            ),
            (
                "disallow_ref_params",
                offset_of!(C, disallow_ref_params),
                opcode_cost + 25,
            ),
            (
                "disallow_v128_declarations",
                offset_of!(C, disallow_v128_declarations),
                opcode_cost + 26,
            ),
            (
                "disallow_float_declarations",
                offset_of!(C, disallow_float_declarations),
                opcode_cost + 27,
            ),
            (
                "disallow_text_format",
                offset_of!(C, disallow_text_format),
                opcode_cost + 28,
            ),
            // 3 bytes of padding
            (
                "stack_model_version",
                offset_of!(C, stack_model_version),
                opcode_cost + 32,
            ),
            (
                "centralized_errors",
                offset_of!(C, centralized_errors),
                opcode_cost + 36,
            ),
            (
                "disallow_non_function_imports",
                offset_of!(C, disallow_non_function_imports),
                opcode_cost + 37,
            ),
            // 2 bytes of padding
        ];
        for (field, offset, expected) in offsets {
            assert_eq!(offset, expected, "offset of {field}");
        }
        assert_eq!(size_of::<C>(), opcode_cost + 40);
    }

    fn c_config() -> vm_exec_instance_config_t {
        vm_exec_instance_config_t {
            // all fields are u32: zero is a valid value
            opcode_cost: unsafe { std::mem::zeroed() },
            opcode_version: 1,
            disallow_start_function: true,
            disallow_ref_params: true,
            disallow_v128_declarations: true,
            disallow_float_declarations: true,
            disallow_text_format: true,
            stack_model_version: 1,
            centralized_errors: true,
            disallow_non_function_imports: true,
            meter_locals_per_function: true,
            unmetered_locals: 2,
            local_allocate_cost: 6,
            max_memory_grow: 3,
            max_memory_grow_delta: 4,
        }
    }

    #[test]
    fn every_field_is_converted() {
        let mut c_config = c_config();
        c_config.opcode_cost.opcode_i32add = 5;
        let config = c_config.to_instance_config().unwrap();
        assert_eq!(config.opcode_version, OpcodeVersion::V1_1);
        assert!(config.disallow_start_function);
        assert!(config.disallow_ref_params);
        assert!(config.disallow_v128_declarations);
        assert!(config.disallow_float_declarations);
        assert!(config.disallow_text_format);
        assert_eq!(config.stack_model_version, StackModelVersion::V1_0);
        assert!(config.centralized_errors);
        assert!(config.disallow_non_function_imports);
        assert!(config.meter_locals_per_function);
        assert_eq!(config.unmetered_locals, 2);
        assert_eq!(config.local_allocate_cost, 6);
        assert_eq!(config.max_memory_grow, 3);
        assert_eq!(config.max_memory_grow_delta, 4);
        assert_eq!(config.opcode_cost.opcode_i32add, 5);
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
