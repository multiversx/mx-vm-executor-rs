//! The limits of `contract_limits.rs` (executor crate), each checked at the limit (accepted) and
//! one above it (rejected), so that a change in the validator of the wasmparser fork, which
//! enforces most of them, is noticed.
//!
//! Elsewhere: tables and element segments in `table_declaration_test.rs`; imports in
//! `imports_test.rs`; function params, results and locals (with metering on and off) in
//! `limits_test.rs`.

mod common;

use common::{assert_rejected, compile_under_every_opcode_version as compile};
use multiversx_chain_vm_executor::{
    MAX_BR_TABLE_TARGETS, MAX_DATA_SEGMENTS, MAX_FUNCTIONS, MAX_GLOBALS, MAX_MEMORIES,
    MAX_MEMORY_PAGES, MAX_NAME_BYTES, MAX_TYPES,
};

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
    assert_rejected(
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
    assert_rejected(
        &contract(&items(1, MAX_FUNCTIONS - 1)),
        "funcs count is out of bounds",
    );
}

#[test]
fn type_count_is_capped() {
    // explicit type definitions are not merged; `$init` reuses the first one
    compile(&contract(&repeat("(type (func))", MAX_TYPES))).unwrap();
    assert_rejected(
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

// ---- globals and data ----

#[test]
fn global_count_is_capped() {
    let global = "(global i32 (i32.const 0))";
    compile(&contract(&repeat(global, MAX_GLOBALS))).unwrap();
    assert_rejected(
        &contract(&repeat(global, MAX_GLOBALS + 1)),
        "globals count is out of bounds",
    );
}

#[test]
fn data_segment_count_is_capped() {
    let segment = r#"(data (i32.const 0) "")"#;
    compile(&contract(&repeat(segment, MAX_DATA_SEGMENTS))).unwrap();
    assert_rejected(
        &contract(&repeat(segment, MAX_DATA_SEGMENTS + 1)),
        "segments count is out of bounds",
    );
}

// ---- memory ----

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
fn memory_size_is_capped() {
    let max = MAX_MEMORY_PAGES;
    let over = MAX_MEMORY_PAGES + 1;
    compile(&with_memory(&format!("(memory {max})"))).unwrap();
    compile(&with_memory(&format!("(memory 1 {max})"))).unwrap();
    // without a maximum, the minimum counts; with one, the maximum
    assert_rejected(
        &with_memory(&format!("(memory {over})")),
        "memory size exceeds maximum allowed",
    );
    assert_rejected(
        &with_memory(&format!("(memory 1 {over})")),
        "memory size exceeds maximum allowed",
    );
}

#[test]
fn memory_count_is_capped() {
    assert_eq!(MAX_MEMORIES, 1);
    assert_rejected(&with_memory("(memory 1) (memory 1)"), "multiple memories");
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

// ---- names and exports ----

#[test]
fn name_length_is_capped() {
    let export = |bytes: u32| {
        format!(
            r#"(module
  (func $init)
  (memory 1)
  (export "memory" (memory 0))
  (export "{}" (func $init)))"#,
            "a".repeat(bytes as usize)
        )
    };
    compile(&export(MAX_NAME_BYTES)).unwrap();
    assert_rejected(&export(MAX_NAME_BYTES + 1), "string size out of bounds");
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
