//! The globals that the middlewares inject are reached by the host through their export names
//! (`metering_points_limit`, `stack_weight`, ...). A contract may export globals of its own under
//! the same names: the host must never read or write those, under any config, for fresh and cached
//! instances. A middleware that always runs replaces the contract's export with its own; the stack
//! limit only runs with the stack model on, so with it off the host must not touch `stack_weight`
//! at all (advisory finding "stack counter reset overwrites a contract-exported global named
//! stack_weight when stack model is off").

use multiversx_chain_vm_executor::{
    BreakpointValueLegacy, CompilationOptionsLegacy, ExecutorLegacy, InstanceConfig,
    InstanceLegacy, StackModelVersion, VMHooksLegacyDefault,
};
use multiversx_chain_vm_executor_wasmer::WasmerExecutor;
use wat::parse_bytes as wat2wasm;

const OPTIONS: CompilationOptionsLegacy = CompilationOptionsLegacy {
    gas_limit: 1_000_000,
    opcode_trace: false,
};

/// Every name under which a middleware injects a global.
const RESERVED_NAMES: [&str; 6] = [
    "metering_points_limit",
    "metering_points_used",
    "breakpoint_value",
    "opcode_control_memory_grow_count",
    "opcode_control_operand_backup",
    "stack_weight",
];

/// The value that the contract gives its global of the reserved name `index`: large, so that the
/// host would notice it as points used or as a breakpoint value.
fn own_value(index: usize) -> i64 {
    1_000_000_000_000 + index as i64
}

/// A contract that exports a mutable `i64` global under every reserved name, and an endpoint
/// `check` that traps if any of them no longer has the value the contract gave it.
fn contract_wat() -> String {
    let mut globals = String::new();
    let mut checks = String::new();
    for (index, name) in RESERVED_NAMES.iter().enumerate() {
        let value = own_value(index);
        globals.push_str(&format!(
            "(global $g{index} (mut i64) (i64.const {value})) (export \"{name}\" (global $g{index}))\n"
        ));
        checks.push_str(&format!(
            "(if (i64.ne (global.get $g{index}) (i64.const {value})) (then unreachable))\n"
        ));
    }
    format!(
        "(module (memory 1) (export \"memory\" (memory 0))
           {globals}
           (func (export \"check\") {checks}))"
    )
}

fn executor(version: StackModelVersion) -> WasmerExecutor {
    let mut executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
    executor
        .set_instance_config(InstanceConfig {
            stack_model_version: version,
            ..InstanceConfig::default()
        })
        .unwrap();
    executor
}

/// Uses every host accessor of an injected global around calls of `check`: the calls must
/// succeed (the contract's globals are untouched), and what the host reads must be its own.
fn exercise(instance: &dyn InstanceLegacy, version: StackModelVersion) {
    for _ in 0..3 {
        instance.set_points_limit(OPTIONS.gas_limit).unwrap();
        instance.set_points_used(0).unwrap();
        instance
            .set_breakpoint_value(BreakpointValueLegacy::None)
            .unwrap();
        instance
            .call("check")
            .unwrap_or_else(|e| panic!("{version:?}: a contract global was changed ({e})"));
        assert!(instance.get_points_used().unwrap() < OPTIONS.gas_limit);
        assert_eq!(
            instance.get_breakpoint_value().unwrap(),
            BreakpointValueLegacy::None
        );
        instance.reset().unwrap();
    }
}

#[test]
fn the_host_never_reaches_a_contract_global_of_a_reserved_name() {
    let wat = contract_wat();
    let wasm = wat2wasm(wat.as_bytes()).unwrap();
    for version in [StackModelVersion::Unconstrained, StackModelVersion::V1_0] {
        let executor = executor(version);
        let instance = executor.new_instance(&wasm, &OPTIONS).unwrap();
        exercise(instance.as_ref(), version);

        let cache = instance.cache().unwrap();
        drop(instance);
        let instance = executor.new_instance_from_cache(&cache, &OPTIONS).unwrap();
        exercise(instance.as_ref(), version);
    }
}
