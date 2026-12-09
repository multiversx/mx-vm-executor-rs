//! The limits of `contract_limits.rs` (executor crate), each checked at the limit (accepted) and
//! one above it (rejected), so that a change in the validator of the wasmparser fork, which
//! enforces most of them, is noticed.
//!
//! Locals are limited by the validator and again by the metering middleware (always on).
//!
//! Elsewhere: tables and element segments in `table_declaration_test.rs`; imports in
//! `imports_test.rs`; memory declarations and `memory.grow` in `memory_test.rs`.

mod common;

use common::{
    assert_refused_by_validator, assert_rejected, compile_under_every_opcode_version as compile,
    validator_error,
};
use multiversx_chain_vm_executor::CodedError;
use multiversx_chain_vm_executor::{
    COMPILATION_FAILED, CompilationOptionsLegacy, ExecutorLegacy, InstanceConfig,
    MAX_BR_TABLE_TARGETS, MAX_DATA_SEGMENTS, MAX_FUNCTION_LOCALS, MAX_FUNCTION_NAME_LENGTH,
    MAX_FUNCTION_PARAMS, MAX_FUNCTION_RESULTS, MAX_FUNCTIONS, MAX_GLOBALS, MAX_NAME_BYTES,
    MAX_TYPES, VMHooksLegacyDefault,
};
use multiversx_chain_vm_executor_wasmer::WasmerExecutor;
use wat::parse_bytes as wat2wasm;

/// A contract with `items` inserted before its `init` function and its exports.
fn contract(items: &str) -> String {
    format!(
        r#"(module
  {items}
  (func $init)
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))"#
    )
}

fn repeat(item: &str, n: u32) -> String {
    item.repeat(n as usize)
}

// ---- functions and types ----

#[test]
fn function_count_is_capped() {
    // `$init` is one of them
    compile(&contract(&repeat("(func)", MAX_FUNCTIONS - 1))).unwrap();
    assert_refused_by_validator(
        &contract(&repeat("(func)", MAX_FUNCTIONS)),
        "funcs count is out of bounds",
    );
}

#[test]
fn imported_and_defined_functions_count_together() {
    let import = r#"(import "env" "getGasLeft" (func (result i64)))"#;
    let items = |imports: u32, defined: u32| {
        format!("{}{}", repeat(import, imports), repeat("(func)", defined))
    };
    compile(&contract(&items(1, MAX_FUNCTIONS - 2))).unwrap();
    assert_refused_by_validator(
        &contract(&items(1, MAX_FUNCTIONS - 1)),
        "funcs count is out of bounds",
    );
}

#[test]
fn type_count_is_capped() {
    // explicit type definitions are not merged; `$init` reuses the first one
    compile(&contract(&repeat("(type (func))", MAX_TYPES))).unwrap();
    assert_refused_by_validator(
        &contract(&repeat("(type (func))", MAX_TYPES + 1)),
        "types count is out of bounds",
    );
}

#[test]
fn br_table_targets_are_capped() {
    let body = |targets: u32| {
        format!(
            "(func $f (block (br_table {} 0 (i32.const 0))))",
            repeat("0 ", targets)
        )
    };
    compile(&contract(&body(MAX_BR_TABLE_TARGETS))).unwrap();
    assert_rejected(
        &contract(&body(MAX_BR_TABLE_TARGETS + 1)),
        "br_table size is out of bound",
    );
}

// ---- function params, results and locals ----

const MAX_PARAMS: usize = MAX_FUNCTION_PARAMS as usize;
const MAX_LOCALS: usize = MAX_FUNCTION_LOCALS as usize;

/// Compiles and instantiates with unmetered locals, as the Go VM does (the opcode version does
/// not matter here).
fn compile_metered(wat: &str) -> Result<(), String> {
    let mut executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
    executor
        .set_instance_config(InstanceConfig {
            unmetered_locals: 100,
            ..InstanceConfig::default()
        })
        .unwrap();
    let options = CompilationOptionsLegacy {
        gas_limit: 1_000_000_000,
        opcode_trace: false,
    };
    let wasm = wat2wasm(wat.as_bytes()).unwrap();
    executor
        .new_instance(&wasm, &options)
        .map(|_| ())
        .map_err(|e| e.legacy_message())
}

fn with_function(signature: &str, body: &str) -> String {
    contract(&format!("(func $f {signature} {body})"))
}

fn params_wat(params: usize) -> String {
    with_function(&format!("(param {})", "i32 ".repeat(params)), "")
}

fn locals_wat(locals: usize) -> String {
    with_function(&format!("(local {})", "i32 ".repeat(locals)), "")
}

#[test]
fn params_at_the_limit_are_accepted() {
    compile_metered(&params_wat(MAX_PARAMS)).unwrap_or_else(|e| panic!("{MAX_PARAMS} params: {e}"));
}

#[test]
fn params_over_the_limit_are_rejected() {
    let err = compile_metered(&params_wat(MAX_PARAMS + 1)).unwrap_err();
    assert!(err.contains("params size is out of bound"), "{err}");
}

#[test]
fn multiple_results_are_rejected() {
    // the limit is 1 result (Singlepass), not the 100 of wasmparser's multi-value constant
    assert_eq!(MAX_FUNCTION_RESULTS, 1);
    compile_metered(&with_function("(result i32)", "(i32.const 0)"))
        .expect("one result is accepted");
    let wat = with_function("(result i32 i32)", "(i32.const 0) (i32.const 0)");
    assert_eq!(compile_metered(&wat).unwrap_err(), COMPILATION_FAILED);
    let err = validator_error(&wat);
    assert!(err.contains("returns multiple values"), "{err}");
}

#[test]
fn locals_at_the_limit_are_accepted() {
    compile_metered(&locals_wat(MAX_LOCALS)).unwrap_or_else(|e| panic!("{MAX_LOCALS} locals: {e}"));
}

#[test]
fn locals_over_the_limit_are_rejected() {
    let wat = locals_wat(MAX_LOCALS + 1);
    assert_eq!(compile_metered(&wat).unwrap_err(), COMPILATION_FAILED);
    let err = validator_error(&wat);
    assert!(err.to_lowercase().contains("locals"), "{err}");
}

#[test]
fn locals_declared_in_several_groups_count_together() {
    let half = MAX_LOCALS / 2;
    let groups = |a: usize, b: usize| {
        with_function(
            &format!("(local {}) (local {})", "i32 ".repeat(a), "i64 ".repeat(b)),
            "",
        )
    };
    compile_metered(&groups(half, half)).expect("the limit in two groups");
    assert!(compile_metered(&groups(half + 1, half)).is_err());
}

#[test]
fn params_count_toward_the_locals_limit() {
    // the validator limits params + declared locals together (wasmparser counts the params as
    // locals): 100 params + 3900 locals is the largest accepted
    let wat = |locals: usize| {
        with_function(
            &format!(
                "(param {}) (local {})",
                "i32 ".repeat(MAX_PARAMS),
                "i32 ".repeat(locals)
            ),
            "",
        )
    };
    compile_metered(&wat(MAX_LOCALS - MAX_PARAMS)).expect("params + locals == max");
    let over = wat(MAX_LOCALS - MAX_PARAMS + 1);
    assert_eq!(compile_metered(&over).unwrap_err(), COMPILATION_FAILED);
    let err = validator_error(&over);
    assert!(err.to_lowercase().contains("locals"), "{err}");
}

// ---- globals and data ----

#[test]
fn global_count_is_capped() {
    let global = "(global i32 (i32.const 0))";
    compile(&contract(&repeat(global, MAX_GLOBALS))).unwrap();
    assert_refused_by_validator(
        &contract(&repeat(global, MAX_GLOBALS + 1)),
        "globals count is out of bounds",
    );
}

#[test]
fn data_segment_count_is_capped() {
    let segment = r#"(data (i32.const 0) "")"#;
    compile(&contract(&repeat(segment, MAX_DATA_SEGMENTS))).unwrap();
    assert_refused_by_validator(
        &contract(&repeat(segment, MAX_DATA_SEGMENTS + 1)),
        "segments count is out of bounds",
    );
}

// ---- names and exports ----

#[test]
fn name_length_is_capped() {
    // a global is not an endpoint, so only the parser's limit applies to its name
    let global_export = |bytes: u32| {
        format!(
            r#"(module
  (func $init)
  (global $g i32 (i32.const 0))
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init))
  (export "{}" (global $g)))"#,
            "a".repeat(bytes as usize)
        )
    };
    compile(&global_export(MAX_NAME_BYTES)).unwrap();
    assert_refused_by_validator(
        &global_export(MAX_NAME_BYTES + 1),
        "string size out of bounds",
    );

    // the name of an endpoint is limited much lower, by the prepass (`check_function_name`)
    let endpoint = |bytes: usize| {
        format!(
            r#"(module
  (func $init)
  (memory 1)
  (export "memory" (memory 0))
  (export "{}" (func $init)))"#,
            "a".repeat(bytes)
        )
    };
    compile(&endpoint(MAX_FUNCTION_NAME_LENGTH - 1)).unwrap();
    assert_rejected(
        &endpoint(MAX_FUNCTION_NAME_LENGTH),
        "invalid function (invalid name)",
    );
}

/// Known gap: exports are not limited by count (the fork's `MAX_WASM_EXPORTS` only applies to
/// module-linking types); one function can be exported under any number of names. If a limit is
/// added, this test must change with it.
#[test]
fn exports_are_not_limited_by_count() {
    let exports: String = (0..2_000)
        .map(|i| format!(r#"(export "e{i}" (func $init))"#))
        .collect();
    compile(&contract(&exports)).unwrap();
}
