//! Table declarations, checked under every config, before compilation.
//!
//! The prepass (`wasmer_module_prepass.rs`) applies the rules of the Go VM validator
//! (`verifyTableSection`, `verifyImportSection`): a table must hold `funcref`, declare a maximum,
//! `min <= max <= MAX_TABLE_ELEMENTS` (table imports: `imports_test.rs`). The validator of the
//! wasmparser fork limits the number of tables and the items of an element segment.

mod common;

use common::{
    assert_refused_by_validator, assert_rejected, compile_under_every_opcode_version as compile,
};
use multiversx_chain_vm_executor::{MAX_ELEMENT_SEGMENT_ITEMS, MAX_TABLE_ELEMENTS, MAX_TABLES};

/// A contract with the given table, used through an element segment and `call_indirect`.
fn with_table(table: &str) -> String {
    format!(
        r#"(module
  (type $void (func))
  {table}
  (func $f)
  (elem (i32.const 0) $f)
  (func $init (call_indirect (type $void) (i32.const 0)))
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))"#
    )
}

#[test]
fn bounded_funcref_table_is_accepted() {
    let max = MAX_TABLE_ELEMENTS;
    compile(&with_table("(table 1 1 funcref)")).unwrap();
    compile(&with_table(&format!("(table 1 {max} funcref)"))).unwrap();
    compile(&with_table(&format!("(table {max} {max} funcref)"))).unwrap();
}

#[test]
fn module_without_table_is_accepted() {
    compile(
        r#"(module
  (func $init)
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))"#,
    )
    .unwrap();
}

#[test]
fn table_without_maximum_is_rejected() {
    assert_rejected(
        &with_table("(table 1 funcref)"),
        "table must declare a maximum size",
    );
}

#[test]
fn table_maximum_over_the_limit_is_rejected() {
    let over = MAX_TABLE_ELEMENTS + 1;
    assert_rejected(
        &with_table(&format!("(table 1 {over} funcref)")),
        "table maximum exceeds the allowed limit",
    );
    assert_rejected(
        &with_table("(table 1 0xffffffff funcref)"),
        "table maximum exceeds the allowed limit",
    );
}

#[test]
fn table_minimum_over_its_maximum_is_rejected() {
    // the validator refuses it too, but the prepass runs first
    assert_rejected(
        &with_table("(table 2 1 funcref)"),
        "table minimum exceeds its maximum",
    );
}

#[test]
fn externref_table_is_rejected() {
    let wat = r#"(module
  (table 1 1 externref)
  (func $init)
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))"#;
    assert_rejected(wat, "table element type must be funcref");
}

#[test]
fn table_count_is_capped() {
    let tables = |n: u32| {
        format!(
            r#"(module
  {}
  (func $init)
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))"#,
            "(table 1 1 funcref)".repeat(n as usize)
        )
    };
    compile(&tables(MAX_TABLES)).unwrap();
    assert_refused_by_validator(&tables(MAX_TABLES + 1), "multiple tables");
}

#[test]
fn element_segment_items_are_capped() {
    let max = MAX_TABLE_ELEMENTS;
    let segment = |items: u32| {
        format!(
            r#"(module
  (table {max} {max} funcref)
  (func $f)
  (elem (i32.const 0) {})
  (func $init)
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))"#,
            "$f ".repeat(items as usize)
        )
    };
    compile(&segment(MAX_ELEMENT_SEGMENT_ITEMS)).unwrap();
    assert_refused_by_validator(
        &segment(MAX_ELEMENT_SEGMENT_ITEMS + 1),
        "num_elements is out of bounds",
    );
}
