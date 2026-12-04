//! Memory: what a contract may declare, and how far it may grow.
//!
//! Declaration (checked at instantiation, `validate_memories` / `validate_memory`): exactly one
//! memory, exported once, of at most `MAX_MEMORY_PAGES` (its maximum, or its minimum when it
//! declares none). The validator of the wasmparser fork refuses a second memory, a minimum above
//! the maximum, and the features that are off (shared memory, memory64).
//!
//! Growth (`wasmer_opcode_control.rs`, always compiled in):
//! - at most `MAX_MEMORY_GROW_INSTRUCTIONS` `memory.grow` instructions in a module (compile time);
//! - at most `max_memory_grow` executions of `memory.grow` (a counter in the instance), and at most
//!   `max_memory_grow_delta` pages each: over either, the call stops with breakpoint `MemoryLimit`;
//! - within them, the wasm rules: past the declared maximum, `memory.grow` returns -1.
//!
//! The Go VM tests the same limits end to end (`TestExecution_Opcodes_MemoryGrow*`).

mod common;

use common::{assert_rejected, compile_under_every_opcode_version as compile};
use multiversx_chain_vm_executor::{
    BreakpointValueLegacy, CompilationOptionsLegacy, ExecutorLegacy, InstanceConfig,
    InstanceLegacy, MAX_MEMORIES, MAX_MEMORY_GROW_INSTRUCTIONS, MAX_MEMORY_PAGES,
    VMHooksLegacyDefault,
};
use multiversx_chain_vm_executor::{CodedError, ErrorCode};
use multiversx_chain_vm_executor_wasmer::WasmerExecutor;
use wat::parse_bytes as wat2wasm;

const PAGE: u64 = 65536;
const TOO_LARGE: &str = "memory size exceeds maximum allowed";

// ---- declaration ----

fn with_memory(memory: &str) -> String {
    format!(
        r#"(module
  (func $init)
  {memory}
  (export "memory" (memory 0))
  (export "init" (func $init)))"#
    )
}

#[test]
fn minimum_only_counts_when_there_is_no_maximum() {
    compile(&with_memory(&format!("(memory {MAX_MEMORY_PAGES})"))).unwrap();
    assert_rejected(
        &with_memory(&format!("(memory {})", MAX_MEMORY_PAGES + 1)),
        TOO_LARGE,
    );
}

#[test]
fn maximum_counts_when_declared() {
    let (max, over) = (MAX_MEMORY_PAGES, MAX_MEMORY_PAGES + 1);
    compile(&with_memory(&format!("(memory 1 {max})"))).unwrap();
    compile(&with_memory(&format!("(memory {max} {max})"))).unwrap();
    // a small minimum does not help
    assert_rejected(&with_memory(&format!("(memory 1 {over})")), TOO_LARGE);
    assert_rejected(&with_memory(&format!("(memory 0 {over})")), TOO_LARGE);
}

#[test]
fn empty_memory_is_accepted() {
    compile(&with_memory("(memory 0)")).unwrap();
    compile(&with_memory("(memory 0 0)")).unwrap();
}

#[test]
fn minimum_over_maximum_is_rejected() {
    assert_rejected(
        &with_memory("(memory 2 1)"),
        "size minimum must not be greater than maximum",
    );
}

#[test]
fn sizes_over_the_validator_cap_are_rejected() {
    // the fork's own cap (1000 pages) answers before the executor's, with upstream's message
    for memory in ["(memory 1001)", "(memory 1 1001)", "(memory 1 65536)"] {
        assert_rejected(
            &with_memory(memory),
            "memory size must be at most 65536 pages",
        );
    }
}

#[test]
fn shared_memory_and_memory64_are_rejected() {
    assert_rejected(
        &with_memory("(memory 1 1 shared)"),
        "threads must be enabled for shared memories",
    );
    assert_rejected(
        &with_memory("(memory i64 1 1)"),
        "memory64 must be enabled for 64-bit memories",
    );
}

#[test]
fn memory_count_is_capped() {
    assert_eq!(MAX_MEMORIES, 1);
    assert_rejected(&with_memory("(memory 1) (memory 1)"), "multiple memories");
}

#[test]
fn memory_is_required() {
    assert_rejected(
        r#"(module (func $init) (export "init" (func $init)))"#,
        "no memory declared in smart contract",
    );
}

#[test]
fn memory_must_be_exported_once() {
    assert_rejected(
        r#"(module
  (func $init)
  (memory 1)
  (export "init" (func $init)))"#,
        "no memory declared in smart contract",
    );
    assert_rejected(
        r#"(module
  (func $init)
  (memory 1)
  (export "memory" (memory 0))
  (export "memory2" (memory 0))
  (export "init" (func $init)))"#,
        "more than one memory declared in smart contract",
    );
}

// ---- growth ----

/// A contract whose `run` executes `memory.grow(delta)` `grows` times, and stores the result of
/// the last one at address 0.
fn grow_wat(memory: &str, grows: u32, delta: i32) -> String {
    format!(
        r#"(module
  (memory {memory})
  (export "memory" (memory 0))
  (func $init)
  (export "init" (func $init))
  (func $run (local $i i32)
    (block $done
      (loop $next
        (br_if $done (i32.ge_u (local.get $i) (i32.const {grows})))
        (i32.store (i32.const 0) (memory.grow (i32.const {delta})))
        (local.set $i (i32.add (local.get $i) (i32.const 1)))
        (br $next))))
  (export "run" (func $run)))"#
    )
}

fn instance(
    wat: &str,
    max_memory_grow: u32,
    max_memory_grow_delta: u32,
) -> Box<dyn InstanceLegacy> {
    try_instance(wat, max_memory_grow, max_memory_grow_delta).unwrap()
}

fn try_instance(
    wat: &str,
    max_memory_grow: u32,
    max_memory_grow_delta: u32,
) -> Result<Box<dyn InstanceLegacy>, String> {
    let mut executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
    executor
        .set_instance_config(InstanceConfig {
            max_memory_grow,
            max_memory_grow_delta,
            ..InstanceConfig::default()
        })
        .unwrap();
    let options = CompilationOptionsLegacy {
        gas_limit: 1_000_000,
        opcode_trace: false,
    };
    executor
        .new_instance(&wat2wasm(wat.as_bytes()).unwrap(), &options)
        .map_err(|e| e.legacy_message())
}

fn pages(instance: &dyn InstanceLegacy) -> u64 {
    instance.memory_length().unwrap() / PAGE
}

/// The result of the last `memory.grow`, stored at address 0.
fn last_result(instance: &dyn InstanceLegacy) -> i32 {
    i32::from_le_bytes(instance.memory_load(0, 4).unwrap().try_into().unwrap())
}

fn assert_memory_limit(instance: &dyn InstanceLegacy) {
    assert!(instance.call("run").is_err(), "the call must stop");
    assert_eq!(
        instance.get_breakpoint_value().unwrap(),
        BreakpointValueLegacy::MemoryLimit
    );
}

#[test]
fn grow_returns_the_previous_size() {
    let instance = instance(&grow_wat("1 20", 1, 3), 10, 10);
    instance.call("run").unwrap();
    assert_eq!(pages(&*instance), 4);
    assert_eq!(last_result(&*instance), 1);
}

#[test]
fn grow_up_to_the_declared_maximum() {
    let instance = instance(&grow_wat("1 20", 19, 1), 100, 10);
    instance.call("run").unwrap();
    assert_eq!(pages(&*instance), MAX_MEMORY_PAGES as u64);
}

#[test]
fn grow_past_the_declared_maximum_returns_minus_one() {
    let instance = instance(&grow_wat("1 2", 1, 2), 10, 10);
    instance.call("run").unwrap();
    assert_eq!(last_result(&*instance), -1);
    assert_eq!(pages(&*instance), 1);
    assert_eq!(
        instance.get_breakpoint_value().unwrap(),
        BreakpointValueLegacy::None
    );
}

#[test]
fn grow_count_is_capped() {
    let max_grows = 10;
    instance(&grow_wat("1 20", max_grows - 1, 1), max_grows, 10)
        .call("run")
        .unwrap();
    instance(&grow_wat("1 20", max_grows, 1), max_grows, 10)
        .call("run")
        .unwrap();
    let over = instance(&grow_wat("1 20", max_grows + 1, 1), max_grows, 10);
    assert_memory_limit(&*over);
    // the grow over the limit did not happen
    assert_eq!(pages(&*over), 1 + max_grows as u64);
}

#[test]
fn grow_delta_is_capped() {
    let max_delta = 10;
    for delta in [max_delta - 1, max_delta] {
        let instance = instance(&grow_wat("1 20", 1, delta), 10, max_delta as u32);
        instance.call("run").unwrap();
        assert_eq!(pages(&*instance), 1 + delta as u64);
    }
    let over = instance(&grow_wat("1 20", 1, max_delta + 1), 10, max_delta as u32);
    assert_memory_limit(&*over);
    assert_eq!(pages(&*over), 1);
}

#[test]
fn negative_delta_is_over_the_delta_limit() {
    // `memory.grow` takes its operand as unsigned: -1 asks for 0xffff_ffff pages
    for delta in [-1, i32::MIN] {
        let over = instance(&grow_wat("1 20", 1, delta), 10, 10);
        assert_memory_limit(&*over);
        assert_eq!(pages(&*over), 1);
    }
}

/// Like [`grow_wat`], but the delta is loaded from address 4, so it reaches the injected check
/// as a computed value (in a register) rather than as a constant.
fn grow_loaded_delta_wat(memory: &str) -> String {
    format!(
        r#"(module
  (memory {memory})
  (export "memory" (memory 0))
  (func $init)
  (export "init" (func $init))
  (func $run
    (i32.store (i32.const 0) (memory.grow (i32.load (i32.const 4)))))
  (export "run" (func $run)))"#
    )
}

fn instance_with_loaded_delta(delta: i32, max_memory_grow_delta: u32) -> Box<dyn InstanceLegacy> {
    let instance = instance(&grow_loaded_delta_wat("1 20"), 10, max_memory_grow_delta);
    instance.memory_store(4, &delta.to_le_bytes()).unwrap();
    instance
}

/// The `memory.grow` operand is an i32, and so is the global the injected check backs it up in.
/// A constant and a computed operand must be checked the same way, whatever their top bit.
#[test]
fn loaded_delta_is_checked_like_a_constant_one() {
    let max_delta = 10;
    for delta in [0, 1, max_delta - 1, max_delta] {
        let instance = instance_with_loaded_delta(delta, max_delta as u32);
        instance.call("run").unwrap();
        assert_eq!(pages(&*instance), 1 + delta as u64);
        assert_eq!(last_result(&*instance), 1);
    }
    for delta in [max_delta + 1, i32::MAX, i32::MIN, -1] {
        let over = instance_with_loaded_delta(delta, max_delta as u32);
        assert_memory_limit(&*over);
        assert_eq!(pages(&*over), 1, "delta {delta}");
    }
}

/// With a delta limit of `u32::MAX`, every operand passes the check (none is above it); wasm
/// then refuses the grows past the declared maximum.
#[test]
fn delta_limit_of_u32_max_lets_every_operand_through() {
    for delta in [1, -1, i32::MIN] {
        let instance = instance_with_loaded_delta(delta, u32::MAX);
        instance.call("run").unwrap();
        let grown = delta == 1;
        assert_eq!(pages(&*instance), if grown { 2 } else { 1 });
        assert_eq!(last_result(&*instance), if grown { 1 } else { -1 });
    }
    for delta in [1, -1, i32::MIN] {
        let instance = instance(&grow_wat("1 20", 1, delta), 10, u32::MAX);
        instance.call("run").unwrap();
        assert_eq!(last_result(&*instance), if delta == 1 { 1 } else { -1 });
    }
}

#[test]
fn zero_delta_counts_toward_the_grow_limit() {
    let instance = instance(&grow_wat("1 20", 3, 0), 2, 10);
    assert_memory_limit(&*instance);
}

#[test]
fn grow_limits_of_zero_forbid_growing() {
    // `max_memory_grow` 0: no `memory.grow` may run, even of 0 pages
    assert_memory_limit(&*instance(&grow_wat("1 20", 1, 0), 0, 10));
    // `max_memory_grow_delta` 0: only grows of 0 pages
    instance(&grow_wat("1 20", 1, 0), 10, 0)
        .call("run")
        .unwrap();
    assert_memory_limit(&*instance(&grow_wat("1 20", 1, 1), 10, 0));
}

#[test]
fn grow_count_accumulates_over_calls() {
    let instance = instance(&grow_wat("1 20", 2, 1), 3, 10);
    instance.call("run").unwrap();
    // 2 more grows: the third is allowed, the fourth is over
    assert_memory_limit(&*instance);
    assert_eq!(pages(&*instance), 4);
}

#[test]
fn reset_restores_the_grow_count() {
    let instance = instance(&grow_wat("1 20", 2, 1), 3, 10);
    instance.call("run").unwrap();
    instance.reset().unwrap();
    assert_eq!(pages(&*instance), 1);
    instance.call("run").unwrap();
    assert_eq!(pages(&*instance), 3);
}

/// Known gap: `MAX_MEMORY_PAGES` limits the declaration only. A memory without a declared
/// maximum can grow past it, up to `max_memory_grow * max_memory_grow_delta` pages.
#[test]
fn memory_without_maximum_can_grow_past_the_page_limit() {
    let instance = instance(&grow_wat("1", 3, 10), 10, 10);
    instance.call("run").unwrap();
    assert_eq!(pages(&*instance), 31);
    assert!(pages(&*instance) > MAX_MEMORY_PAGES as u64);
}

#[test]
fn memory_grow_instructions_are_capped() {
    let wat = |grows: usize| {
        format!(
            r#"(module
  (memory 1 20)
  (export "memory" (memory 0))
  (func $init)
  (export "init" (func $init))
  (func $f {}))"#,
            "(drop (memory.grow (i32.const 0)))".repeat(grows)
        )
    };
    try_instance(&wat(MAX_MEMORY_GROW_INSTRUCTIONS), 10, 10).unwrap();
    let err = try_instance(&wat(MAX_MEMORY_GROW_INSTRUCTIONS + 1), 10, 10)
        .err()
        .unwrap();
    assert!(err.contains("memory.grow limit exceeded"), "{err}");
}

#[test]
fn host_grow_is_bound_by_the_declared_maximum_only() {
    // `InstanceLegacy::memory_grow` (used by the Go VM's tests) is not instrumented: the grow
    // limits do not apply to it, the declared maximum does
    let instance = instance(&grow_wat("1 20", 0, 0), 0, 0);
    assert_eq!(instance.memory_grow(19).unwrap(), 1);
    assert_eq!(pages(&*instance), 20);
    assert!(instance.memory_grow(1).is_err());
}

/// The memory section is checked by the prepass. With `centralized_errors` it runs first and
/// gives these their own errors; without it, the validator, which runs first, refuses them as it
/// did in the released VM.
#[test]
fn memory_declarations_are_checked_before_compiling() {
    let cases = [
        (
            "(memory 1) (memory 1)",
            ErrorCode::MultipleMemories,
            "could not create wasmer instance: multiple memories",
            "Validation error: multiple memories",
        ),
        (
            "(memory 2 1)",
            ErrorCode::MemoryMinimumOverMaximum,
            "could not create wasmer instance: memory minimum over maximum",
            "Validation error: size minimum must not be greater than maximum",
        ),
    ];
    let options = CompilationOptionsLegacy {
        gas_limit: 1_000_000,
        opcode_trace: false,
    };
    for (memory, code, short, legacy) in cases {
        let wat = with_memory(memory);
        let wasm = wat2wasm(wat.as_bytes()).unwrap();
        for centralized_errors in [true, false] {
            let mut executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
            executor
                .set_instance_config(InstanceConfig {
                    centralized_errors,
                    ..InstanceConfig::default()
                })
                .unwrap();
            let err = executor.new_instance(&wasm, &options).err().unwrap();
            if centralized_errors {
                assert_eq!(err.code(), code, "{memory}");
                assert_eq!(err.short_message().to_string(), short, "{memory}");
            } else {
                assert!(
                    err.legacy_message().starts_with(legacy),
                    "{memory}: {err:?}"
                );
            }
        }
    }
}
