//! The stack limit middleware (`wasmer_stack_limit.rs`): a per-instance frame weight counter that
//! traps (breakpoint 6) before the native stack is in danger, the same on every platform. There is
//! no separate depth limit: every frame weighs at least the base weight, so the budget bounds the
//! depth too.
//!
//! The expected frame counts below follow from the weights of stack model V1_0: a function with
//! no params weighs `80 + 8 * locals + 16 * max operand height`, and the weight budget is 262144.

use multiversx_chain_vm_executor::{
    BreakpointValueLegacy, CompilationOptionsLegacy, ExecutorGasSchedule, ExecutorLegacy,
    InstanceConfig, InstanceLegacy, StackModelVersion, VMHooksLegacyDefault,
};
use multiversx_chain_vm_executor_wasmer::WasmerExecutor;
use wasmer::wat2wasm;

const MAX_WEIGHT_V1_0: u64 = 262144;

const OPCODE_COST: u32 = 5;

fn options(metering: bool) -> CompilationOptionsLegacy {
    CompilationOptionsLegacy {
        gas_limit: 10_000_000,
        unmetered_locals: 100,
        max_memory_grow: 0,
        max_memory_grow_delta: 0,
        opcode_trace: false,
        metering,
        runtime_breakpoints: false,
    }
}

fn gas_schedule() -> ExecutorGasSchedule {
    ExecutorGasSchedule {
        opcode_block: OPCODE_COST,
        opcode_br: OPCODE_COST,
        opcode_brif: OPCODE_COST,
        opcode_call: OPCODE_COST,
        opcode_callindirect: OPCODE_COST,
        opcode_drop: OPCODE_COST,
        opcode_else: OPCODE_COST,
        opcode_end: OPCODE_COST,
        opcode_globalget: OPCODE_COST,
        opcode_globalset: OPCODE_COST,
        opcode_i32add: OPCODE_COST,
        opcode_i32const: OPCODE_COST,
        opcode_i32ltu: OPCODE_COST,
        opcode_i32store: OPCODE_COST,
        opcode_if: OPCODE_COST,
        opcode_localallocate: OPCODE_COST,
        opcode_localget: OPCODE_COST,
        ..ExecutorGasSchedule::default()
    }
}

fn new_instance(
    wat: &str,
    version: StackModelVersion,
    metering: bool,
) -> Result<Box<dyn InstanceLegacy>, String> {
    let mut executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
    executor
        .set_instance_config(InstanceConfig {
            gas_schedule: gas_schedule(),
            stack_model_version: version,
            ..InstanceConfig::default()
        })
        .unwrap();
    let wasm = wat2wasm(wat.as_bytes()).unwrap();
    executor
        .new_instance(&wasm, &options(metering))
        .map_err(|e| e.to_string())
}

fn depth_in_memory(instance: &dyn InstanceLegacy) -> u32 {
    u32::from_le_bytes(instance.memory_load(0, 4).unwrap().try_into().unwrap())
}

/// `$rec` counts the frames it enters (in memory, so that it survives the trap) and calls itself,
/// with `call` or `call_indirect`. `locals` i64 locals enlarge its frame weight.
fn recursive_wat(locals: usize, indirect: bool) -> String {
    let locals = if locals == 0 {
        String::new()
    } else {
        format!("(local {})", "i64 ".repeat(locals))
    };
    let call = if indirect {
        "i32.const 0\n    call_indirect (type $t)"
    } else {
        "call $rec"
    };
    format!(
        r#"(module
  (type $t (func))
  (table 1 1 funcref)
  (elem (i32.const 0) $rec)
  (global $depth (mut i32) (i32.const 0))
  (func $rec {locals}
    global.get $depth
    i32.const 1
    i32.add
    global.set $depth
    i32.const 0
    global.get $depth
    i32.store
    {call})
  (func $run call $rec)
  (func $init)
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init))
  (export "run" (func $run)))"#
    )
}

/// Like `recursive_wat(0, false)`, with a call of an import (a host function) before every
/// recursive call: it makes no difference to the frames that the budget lets in.
fn recursive_with_import_wat() -> String {
    recursive_wat(0, false)
        .replace(
            "(type $t (func))",
            "(type $t (func))\n  (import \"env\" \"getGasLeft\" (func $gas (result i64)))",
        )
        .replace("    {call}", "")
        .replace(
            "    call $rec)\n  (func $run",
            "    call $gas\n    drop\n    call $rec)\n  (func $run",
        )
}

/// How many frames of `$rec` the budget lets in. `$rec` weighs `80 + 8 * locals + 16 * 2` (two
/// operand values at most) and `$run` weighs 80. The limit is the budget minus the heaviest frame
/// of the module (the innermost frame is not counted). `$rec` number k may call on when run's
/// weight plus k frames still fit in the limit.
fn expected_frames(locals: u64) -> u64 {
    let weight_rec = 80 + 8 * locals + 16 * 2;
    let weight_run = 80;
    let limit = MAX_WEIGHT_V1_0 - weight_rec.max(weight_run);
    (limit - weight_run) / weight_rec + 1
}

#[test]
fn the_budget_traps_with_breakpoint_6_at_exactly_n_frames() {
    for indirect in [false, true] {
        for locals in [1000usize, 3000] {
            let instance = new_instance(
                &recursive_wat(locals, indirect),
                StackModelVersion::V1_0,
                false,
            )
            .unwrap();
            assert!(instance.call("run").is_err());
            assert_eq!(
                instance.get_breakpoint_value().unwrap(),
                BreakpointValueLegacy::StackLimit
            );
            assert_eq!(
                depth_in_memory(instance.as_ref()) as u64,
                expected_frames(locals as u64),
                "locals {locals}, indirect {indirect}"
            );
        }
    }
}

#[test]
fn the_budget_also_bounds_the_depth_of_the_smallest_frames() {
    // no locals: the lightest frame a function can have, so the deepest recursion the budget allows
    // (a few thousand levels, far from what the native stack could hold)
    for indirect in [false, true] {
        let instance =
            new_instance(&recursive_wat(0, indirect), StackModelVersion::V1_0, false).unwrap();
        assert!(instance.call("run").is_err());
        assert_eq!(
            instance.get_breakpoint_value().unwrap(),
            BreakpointValueLegacy::StackLimit
        );
        let frames = depth_in_memory(instance.as_ref()) as u64;
        assert_eq!(frames, expected_frames(0), "indirect {indirect}");
        assert!(frames < MAX_WEIGHT_V1_0 / 80 + 1);
    }
}

#[test]
fn the_counter_starts_from_zero_at_every_call() {
    let instance = new_instance(&recursive_wat(0, false), StackModelVersion::V1_0, false).unwrap();
    assert!(instance.call("run").is_err());
    let first = depth_in_memory(instance.as_ref());
    // a trap does not unwind: without the reset the second run would trap at once
    instance
        .set_breakpoint_value(BreakpointValueLegacy::None)
        .unwrap();
    assert!(instance.call("run").is_err());
    assert_eq!(depth_in_memory(instance.as_ref()), 2 * first);
}

/// `$rec` stops after `n` levels, so the whole thing terminates.
fn finite_wat(n: u32) -> String {
    format!(
        r#"(module
  (global $depth (mut i32) (i32.const 0))
  (func $rec
    global.get $depth
    i32.const 1
    i32.add
    global.set $depth
    global.get $depth
    i32.const {n}
    i32.lt_u
    if
      call $rec
    end)
  (func $run call $rec)
  (func $init)
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init))
  (export "run" (func $run)))"#
    )
}

#[test]
fn the_limit_costs_no_gas() {
    let mut used = Vec::new();
    for version in [StackModelVersion::Unconstrained, StackModelVersion::V1_0] {
        let instance = new_instance(&finite_wat(20), version, true).unwrap();
        instance.call("run").unwrap();
        used.push(instance.get_points_used().unwrap());
    }
    assert!(used[0] > 0);
    assert_eq!(used[0], used[1], "gas with the stack model off and on");
}

#[test]
fn a_finite_recursion_under_the_budget_runs_to_the_end() {
    let instance = new_instance(&finite_wat(1000), StackModelVersion::V1_0, false).unwrap();
    instance.call("run").unwrap();
    assert_eq!(
        instance.get_breakpoint_value().unwrap(),
        BreakpointValueLegacy::None
    );
}

#[test]
fn a_finite_recursion_over_the_budget_is_stopped_only_with_the_model_on() {
    // 4000 levels of the lightest frame: over the budget (about 2300 levels), and small enough for
    // the native stack of a test thread
    let instance = new_instance(&finite_wat(4000), StackModelVersion::V1_0, false).unwrap();
    assert!(instance.call("run").is_err());
    assert_eq!(
        instance.get_breakpoint_value().unwrap(),
        BreakpointValueLegacy::StackLimit
    );

    let instance =
        new_instance(&finite_wat(4000), StackModelVersion::Unconstrained, false).unwrap();
    instance.call("run").unwrap();
}

#[test]
fn malformed_bytes_are_rejected_not_compiled_without_limits() {
    let mut executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
    executor
        .set_instance_config(InstanceConfig {
            stack_model_version: StackModelVersion::V1_0,
            ..InstanceConfig::default()
        })
        .unwrap();
    let mut wasm = wat2wasm(finite_wat(5).as_bytes()).unwrap().to_vec();
    wasm.truncate(wasm.len() - 7);
    assert!(executor.new_instance(&wasm, &options(false)).is_err());
}

#[test]
fn the_limit_compiled_in_survives_the_cache() {
    // compiled with the model on, then loaded from the cache: the counters are part of the
    // compiled code, nothing has to be rebuilt for the limit to work
    let mut executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
    executor
        .set_instance_config(InstanceConfig {
            gas_schedule: gas_schedule(),
            stack_model_version: StackModelVersion::V1_0,
            ..InstanceConfig::default()
        })
        .unwrap();
    let wat = recursive_wat(0, false);
    let wasm = wat2wasm(wat.as_bytes()).unwrap();
    let instance = executor.new_instance(&wasm, &options(false)).unwrap();
    let cache = instance.cache().unwrap();
    drop(instance);

    let instance = executor
        .new_instance_from_cache(&cache, &options(false))
        .unwrap();
    assert!(instance.call("run").is_err());
    assert_eq!(
        instance.get_breakpoint_value().unwrap(),
        BreakpointValueLegacy::StackLimit
    );
    assert_eq!(
        depth_in_memory(instance.as_ref()) as u64,
        expected_frames(0)
    );
}

#[test]
fn calls_of_imports_are_not_counted() {
    // the caller of an import is the innermost wasm frame: the host runs next, never this
    // instance's wasm, so the frames that fit are the same as without the import calls
    let instance =
        new_instance(&recursive_with_import_wat(), StackModelVersion::V1_0, false).unwrap();
    assert!(instance.call("run").is_err());
    assert_eq!(
        instance.get_breakpoint_value().unwrap(),
        BreakpointValueLegacy::StackLimit
    );
    assert_eq!(
        depth_in_memory(instance.as_ref()) as u64,
        expected_frames(0)
    );
}
