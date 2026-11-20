//! FFI-safe mirror of `CompilationOptionsLegacy`.

use multiversx_chain_vm_executor::CompilationOptionsLegacy;

/// FFI-safe mirror of `CompilationOptionsLegacy`.
///
/// This is a distinct type rather than a cast of `CompilationOptionsLegacy`
/// itself, so that the general-purpose struct is free to change shape
/// without touching the C ABI, and vice versa. Fields that are `usize` on
/// the Rust side are fixed to `u64` here, since `usize` has no guaranteed
/// width across host platforms.
#[allow(non_camel_case_types)]
#[repr(C)]
pub struct vm_exec_compilation_options_t {
    pub gas_limit: u64,
    pub opcode_trace: bool,
    pub metering: bool,
    pub runtime_breakpoints: bool,
}

impl vm_exec_compilation_options_t {
    pub(crate) fn to_legacy(&self) -> CompilationOptionsLegacy {
        CompilationOptionsLegacy {
            gas_limit: self.gas_limit,
            opcode_trace: self.opcode_trace,
            metering: self.metering,
            runtime_breakpoints: self.runtime_breakpoints,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    /// The layout the Go side compiles against, through the header. The same numbers are checked
    /// there on the cgo type (`TestCompilationOptions_FFILayout` in `wasmer2/wasmer2_test.go`).
    #[test]
    fn layout() {
        assert_eq!(offset_of!(vm_exec_compilation_options_t, gas_limit), 0);
        assert_eq!(offset_of!(vm_exec_compilation_options_t, opcode_trace), 8);
        assert_eq!(offset_of!(vm_exec_compilation_options_t, metering), 9);
        assert_eq!(
            offset_of!(vm_exec_compilation_options_t, runtime_breakpoints),
            10
        );
        assert_eq!(size_of::<vm_exec_compilation_options_t>(), 16);
    }

    #[test]
    fn every_field_is_converted() {
        let options = vm_exec_compilation_options_t {
            gas_limit: 7,
            opcode_trace: true,
            metering: true,
            runtime_breakpoints: true,
        }
        .to_legacy();
        assert_eq!(options.gas_limit, 7);
        assert!(options.opcode_trace && options.metering && options.runtime_breakpoints);
    }
}
