//! Table declarations and non-function imports, checked by the prepass
//! (`wasmer_module_prepass.rs`) under every config, before compilation.
//!
//! The same rules as the Go VM validator (`verifyTableSection`, `verifyImportSection`):
//! a table must hold `funcref`, declare a maximum, `min <= max <= 10_000`; only functions
//! may be imported.

use multiversx_chain_vm_executor::{
    CompilationOptionsLegacy, ExecutorLegacy, InstanceConfig, OpcodeVersion, VMHooksLegacyDefault,
};
use multiversx_chain_vm_executor_wasmer::WasmerExecutor;
use wasmer::wat2wasm;

const OPTIONS: CompilationOptionsLegacy = CompilationOptionsLegacy {
    gas_limit: 1_000_000,
    unmetered_locals: 0,
    max_memory_grow: 0,
    max_memory_grow_delta: 0,
    opcode_trace: false,
    metering: false,
    runtime_breakpoints: false,
};

const ONLY_FUNCTION_IMPORTS: &str = "only function imports are allowed in smart contracts";

fn executor(opcode_version: OpcodeVersion) -> WasmerExecutor {
    let mut executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
    executor
        .set_instance_config(InstanceConfig {
            opcode_version,
            ..InstanceConfig::default()
        })
        .unwrap();
    executor
}

/// Compiles and instantiates under both opcode versions, which must agree.
fn compile(wat: &str) -> Result<(), String> {
    let wasm = wat2wasm(wat.as_bytes()).unwrap();
    let outcomes: Vec<Result<(), String>> = [OpcodeVersion::V1_0, OpcodeVersion::V1_1]
        .into_iter()
        .map(|version| {
            executor(version)
                .new_instance(&wasm, &OPTIONS)
                .map(|_| ())
                .map_err(|e| e.to_string())
        })
        .collect();
    assert_eq!(outcomes[0], outcomes[1], "the opcode versions disagree");
    outcomes.into_iter().next().unwrap()
}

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

fn with_import(import: &str) -> String {
    format!(
        r#"(module
  {import}
  (func $init)
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))"#
    )
}

fn assert_rejected(wat: &str, expected: &str) {
    let err = compile(wat).unwrap_err();
    assert!(err.contains(expected), "expected '{expected}', got: {err}");
}

#[test]
fn bounded_funcref_table_is_accepted() {
    compile(&with_table("(table 1 1 funcref)")).unwrap();
    compile(&with_table("(table 1 10000 funcref)")).unwrap();
    compile(&with_table("(table 10000 10000 funcref)")).unwrap();
}

#[test]
fn module_without_table_is_accepted() {
    compile(&with_import("")).unwrap();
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
    assert_rejected(
        &with_table("(table 1 10001 funcref)"),
        "table maximum exceeds the allowed limit",
    );
    assert_rejected(
        &with_table("(table 1 0xffffffff funcref)"),
        "table maximum exceeds the allowed limit",
    );
}

#[test]
fn table_minimum_over_its_maximum_is_rejected() {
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
fn table_import_is_rejected() {
    assert_rejected(
        &with_import(r#"(import "env" "table" (table 1 1 funcref))"#),
        ONLY_FUNCTION_IMPORTS,
    );
}

#[test]
fn memory_import_is_rejected() {
    let wat = r#"(module
  (import "env" "memory" (memory 1 1))
  (func $init)
  (export "memory" (memory 0))
  (export "init" (func $init)))"#;
    assert_rejected(wat, ONLY_FUNCTION_IMPORTS);
}

#[test]
fn global_import_is_rejected() {
    assert_rejected(
        &with_import(r#"(import "env" "g" (global i32))"#),
        ONLY_FUNCTION_IMPORTS,
    );
}

#[test]
fn function_import_is_accepted() {
    compile(&with_import(
        r#"(import "env" "getGasLeft" (func (result i64)))"#,
    ))
    .unwrap();
}

/// The wasmparser fork caps tables at 1 (`MAX_WASM_TABLES`), imports included.
#[test]
fn second_table_is_rejected() {
    let wat = r#"(module
  (table 1 1 funcref)
  (table 1 1 funcref)
  (func $init)
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))"#;
    assert_rejected(wat, "multiple tables");
}

fn with_functions(imported: usize, defined: usize) -> String {
    let imports: String = (0..imported)
        .map(|i| format!(r#"(import "env" "f{i}" (func))"#))
        .collect();
    let functions = "(func)".repeat(defined);
    format!(
        r#"(module
  {imports}
  {functions}
  (func $init)
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))"#
    )
}

/// The wasmparser fork caps functions at 10_000 (`MAX_WASM_FUNCTIONS`), imported and defined
/// together. `$init` is one of them.
#[test]
fn function_count_is_capped() {
    compile(&with_functions(0, 9_999)).unwrap();
    assert_rejected(&with_functions(0, 10_000), "funcs count is out of bounds");
    // imports count too: these fail the limit before resolution ("unknown import")
    assert_rejected(&with_functions(1, 9_999), "funcs count is out of bounds");
}
