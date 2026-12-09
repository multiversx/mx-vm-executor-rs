//! FFI-safe mirror of `InstanceConfig`.

use multiversx_chain_vm_executor::{InstanceConfig, OpcodeVersion, StackModelVersion};

use crate::capi_operator_cost_table::vm_exec_operator_cost_table_t;

/// FFI-safe mirror of `InstanceConfig`.
///
/// This is a distinct type rather than a cast of `InstanceConfig` itself, so
/// that the general-purpose struct is free to change shape without touching
/// the C ABI, and vice versa. It has the same fields, in the same order.
///
/// The opcode version and the stack model version are passed as their numeric codes, see
/// [`OpcodeVersion::from_u32`] and [`StackModelVersion::from_u32`], since a Rust enum has no
/// stable C representation for out-of-range values.
// Some fields are no longer read by the executor (the rules they used to switch are always on);
// they stay in the C ABI until the host stops sending them.
#[allow(non_camel_case_types)]
#[repr(C)]
pub struct vm_exec_instance_config_t {
    pub opcode_version: u32,
    pub operator_cost_table: vm_exec_operator_cost_table_t,
    pub meter_locals_per_function: bool,
    pub unmetered_locals: u32,
    pub local_allocate_cost: u32,
    pub max_memory_grow: u32,
    pub max_memory_grow_delta: u32,
    pub disallow_start_function: bool,
    pub value_type_whitelist: bool,
    // not read: text is always refused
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
            operator_cost_table: self.operator_cost_table.to_operator_cost_table(),
            meter_locals_per_function: self.meter_locals_per_function,
            unmetered_locals: self.unmetered_locals,
            local_allocate_cost: self.local_allocate_cost,
            max_memory_grow: self.max_memory_grow,
            max_memory_grow_delta: self.max_memory_grow_delta,
            disallow_start_function: self.disallow_start_function,
            value_type_whitelist: self.value_type_whitelist,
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
        let operator_cost_table = size_of::<vm_exec_operator_cost_table_t>();
        assert_eq!(operator_cost_table % 4, 0);
        assert_eq!(align_of::<C>(), 4);
        let offsets = [
            ("opcode_version", offset_of!(C, opcode_version), 0),
            ("operator_cost_table", offset_of!(C, operator_cost_table), 4),
            (
                "meter_locals_per_function",
                offset_of!(C, meter_locals_per_function),
                operator_cost_table + 4,
            ),
            // 3 bytes of padding
            (
                "unmetered_locals",
                offset_of!(C, unmetered_locals),
                operator_cost_table + 8,
            ),
            (
                "local_allocate_cost",
                offset_of!(C, local_allocate_cost),
                operator_cost_table + 12,
            ),
            (
                "max_memory_grow",
                offset_of!(C, max_memory_grow),
                operator_cost_table + 16,
            ),
            (
                "max_memory_grow_delta",
                offset_of!(C, max_memory_grow_delta),
                operator_cost_table + 20,
            ),
            (
                "disallow_start_function",
                offset_of!(C, disallow_start_function),
                operator_cost_table + 24,
            ),
            (
                "value_type_whitelist",
                offset_of!(C, value_type_whitelist),
                operator_cost_table + 25,
            ),
            (
                "disallow_text_format",
                offset_of!(C, disallow_text_format),
                operator_cost_table + 26,
            ),
            // 1 byte of padding
            (
                "stack_model_version",
                offset_of!(C, stack_model_version),
                operator_cost_table + 28,
            ),
            (
                "centralized_errors",
                offset_of!(C, centralized_errors),
                operator_cost_table + 32,
            ),
            (
                "disallow_non_function_imports",
                offset_of!(C, disallow_non_function_imports),
                operator_cost_table + 33,
            ),
            // 2 bytes of padding
        ];
        for (field, offset, expected) in offsets {
            assert_eq!(offset, expected, "offset of {field}");
        }
        assert_eq!(size_of::<C>(), operator_cost_table + 36);
    }

    fn c_config() -> vm_exec_instance_config_t {
        vm_exec_instance_config_t {
            // all fields are u32: zero is a valid value
            operator_cost_table: unsafe { std::mem::zeroed() },
            opcode_version: 1,
            disallow_start_function: true,
            value_type_whitelist: true,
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
        c_config.operator_cost_table.opcode_i32add = 5;
        let config = c_config.to_instance_config().unwrap();
        assert_eq!(config.opcode_version, OpcodeVersion::V1_1);
        assert!(config.disallow_start_function);
        assert!(config.value_type_whitelist);
        assert_eq!(config.stack_model_version, StackModelVersion::V1_0);
        assert!(config.centralized_errors);
        assert!(config.disallow_non_function_imports);
        assert!(config.meter_locals_per_function);
        assert_eq!(config.unmetered_locals, 2);
        assert_eq!(config.local_allocate_cost, 6);
        assert_eq!(config.max_memory_grow, 3);
        assert_eq!(config.max_memory_grow_delta, 4);
        assert_eq!(config.operator_cost_table.opcode_i32add, 5);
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
