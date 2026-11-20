//! Tests at the limits of function parameters and locals.
//!
//! - parameters: at most 100 per function (wasmparser `MAX_WASM_FUNCTION_PARAMS`, the
//!   validator of the wasmer fork);
//! - results: at most 1 per function (multi-value is disabled);
//! - locals: at most 4000 per function, parameters included, enforced by the validator
//!   (`MAX_WASM_FUNCTION_LOCALS`) and again by the metering middleware (`MAX_LOCAL_COUNT`).
//!
//! Each limit is checked at the limit (accepted) and one above (rejected), with metering on and off.

use multiversx_chain_vm_executor::{
    CompilationOptionsLegacy, ExecutorLegacy, InstanceConfig, InstanceLegacy, MAX_FUNCTION_LOCALS,
    MAX_FUNCTION_PARAMS, MAX_FUNCTION_RESULTS, VMHooksLegacyDefault,
};
use multiversx_chain_vm_executor_wasmer::WasmerExecutor;
use wasmer::wat2wasm;

const MAX_PARAMS: usize = MAX_FUNCTION_PARAMS as usize;
const MAX_LOCALS: usize = MAX_FUNCTION_LOCALS as usize;

fn options(metering: bool) -> CompilationOptionsLegacy {
    CompilationOptionsLegacy {
        gas_limit: 1_000_000_000,
        unmetered_locals: 100,
        max_memory_grow: 0,
        max_memory_grow_delta: 0,
        opcode_trace: false,
        metering,
        runtime_breakpoints: false,
    }
}

fn try_instance(wat: &str, metering: bool) -> Result<Box<dyn InstanceLegacy>, String> {
    let mut executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
    executor
        .set_instance_config(InstanceConfig::default())
        .unwrap();
    let wasm = wat2wasm(wat.as_bytes()).unwrap();
    executor
        .new_instance(&wasm, &options(metering))
        .map_err(|e| e.to_string())
}

fn module_with_function(signature: &str, body: &str) -> String {
    format!(
        r#"(module
  (func $f {signature} {body})
  (func $init)
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init))
  (export "run" (func $init)))"#
    )
}

fn params_wat(params: usize) -> String {
    module_with_function(&format!("(param {})", "i32 ".repeat(params)), "")
}

fn locals_wat(locals: usize) -> String {
    module_with_function(&format!("(local {})", "i32 ".repeat(locals)), "")
}

#[test]
fn params_at_the_limit_are_accepted() {
    for metering in [false, true] {
        try_instance(&params_wat(MAX_PARAMS), metering)
            .unwrap_or_else(|e| panic!("{MAX_PARAMS} params, metering={metering}: {e}"));
    }
}

#[test]
fn params_over_the_limit_are_rejected() {
    for metering in [false, true] {
        let err = try_instance(&params_wat(MAX_PARAMS + 1), metering)
            .err()
            .expect("101 params must be rejected");
        assert!(err.contains("params size is out of bound"), "{err}");
    }
}

#[test]
fn multiple_results_are_rejected() {
    // the limit is 1 result, not the 100 of wasmparser's multi-value constant
    assert_eq!(MAX_FUNCTION_RESULTS, 1);
    let ok = module_with_function("(result i32)", "(i32.const 0)");
    try_instance(&ok, true).expect("one result is accepted");
    let two = module_with_function("(result i32 i32)", "(i32.const 0) (i32.const 0)");
    let err = try_instance(&two, true).err().expect("two results");
    assert!(err.contains("returns multiple values"), "{err}");
}

#[test]
fn locals_at_the_limit_are_accepted() {
    for metering in [false, true] {
        try_instance(&locals_wat(MAX_LOCALS), metering)
            .unwrap_or_else(|e| panic!("{MAX_LOCALS} locals, metering={metering}: {e}"));
    }
}

#[test]
fn locals_over_the_limit_are_rejected() {
    for metering in [false, true] {
        let err = try_instance(&locals_wat(MAX_LOCALS + 1), metering)
            .err()
            .expect("4001 locals must be rejected");
        assert!(err.to_lowercase().contains("locals"), "{err}");
    }
}

#[test]
fn locals_declared_in_several_groups_count_together() {
    // 2 groups of 2000 = 4000: accepted; 2001 + 2000: rejected
    let groups = |a: usize, b: usize| {
        module_with_function(
            &format!("(local {}) (local {})", "i32 ".repeat(a), "i64 ".repeat(b)),
            "",
        )
    };
    try_instance(&groups(2000, 2000), true).expect("4000 locals in two groups");
    assert!(try_instance(&groups(2001, 2000), true).is_err());
}

#[test]
fn params_count_toward_the_locals_limit() {
    // the validator limits params + declared locals together (wasmparser counts
    // the params as locals): 100 params + 3900 locals is the largest accepted
    let wat = |locals: usize| {
        module_with_function(
            &format!(
                "(param {}) (local {})",
                "i32 ".repeat(MAX_PARAMS),
                "i32 ".repeat(locals)
            ),
            "",
        )
    };
    for metering in [false, true] {
        try_instance(&wat(MAX_LOCALS - MAX_PARAMS), metering).expect("params + locals == 4000");
        let err = try_instance(&wat(MAX_LOCALS - MAX_PARAMS + 1), metering)
            .err()
            .expect("params + locals == 4001");
        assert!(err.to_lowercase().contains("locals"), "{err}");
    }
}
