//! The kinds of imports a contract may declare: functions only. The prepass
//! (`wasmer_module_prepass.rs`) rejects table, memory and global imports before compiling, under
//! every config (the rule of the Go VM validator, `verifyImportSection`).
//!
//! Imports are not limited by count, only through `MAX_FUNCTIONS`. Import signatures and unknown
//! hooks: `import_signature_test.rs`.

mod common;

use common::{assert_rejected, compile_under_every_opcode_version as compile};
use multiversx_chain_vm_executor::MAX_FUNCTIONS;

const ONLY_FUNCTION_IMPORTS: &str = "only function imports are allowed in smart contracts";

const FUNCTION_IMPORT: &str = r#"(import "env" "getGasLeft" (func (result i64)))"#;

/// A contract with `imports`, a memory of its own and an `init` function.
fn with_imports(imports: &str) -> String {
    format!(
        r#"(module
  {imports}
  (func $init)
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))"#
    )
}

#[test]
fn function_import_is_accepted() {
    compile(&with_imports(FUNCTION_IMPORT)).unwrap();
}

#[test]
fn table_import_is_rejected() {
    assert_rejected(
        &with_imports(r#"(import "env" "table" (table 1 1 funcref))"#),
        ONLY_FUNCTION_IMPORTS,
    );
}

#[test]
fn memory_import_is_rejected() {
    // the imported memory is the contract's only memory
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
        &with_imports(r#"(import "env" "g" (global i32))"#),
        ONLY_FUNCTION_IMPORTS,
    );
}

/// The same hook may be imported any number of times; every import is a function, and counts
/// toward `MAX_FUNCTIONS`.
#[test]
fn repeated_imports_count_as_functions() {
    let imports = |n: u32| FUNCTION_IMPORT.repeat(n as usize);
    // `$init` is a function too
    compile(&with_imports(&imports(MAX_FUNCTIONS - 1))).unwrap();
    assert_rejected(
        &with_imports(&imports(MAX_FUNCTIONS)),
        "funcs count is out of bounds",
    );
}

/// The import object has the module `env` only: an import from any other module name is an unknown
/// import, even for a name that exists in `env`.
#[test]
fn imports_from_other_modules_are_rejected() {
    for module in ["foo", "", "ENV", "env2", "wasi_snapshot_preview1"] {
        assert_rejected(
            &with_imports(&format!(
                r#"(import "{module}" "getGasLeft" (func (result i64)))"#
            )),
            "unknown import",
        );
    }
}

/// Exports and imports are separate namespaces in WebAssembly: an export may have the name of an
/// import, also of an `env` hook, and it is the contract's own function that gets called.
#[test]
fn export_named_like_an_import_is_accepted() {
    let wat = r#"(module
  (import "env" "checkNoPayment" (func $checkNoPayment))
  (func $own)
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $own))
  (export "checkNoPayment" (func $own)))"#;
    compile(wat).unwrap();
}
