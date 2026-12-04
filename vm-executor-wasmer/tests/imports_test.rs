//! The kinds of imports a contract may declare: functions only. With
//! `disallow_non_function_imports`, the prepass (`wasmer_module_prepass.rs`) rejects table, memory
//! and global imports before compiling. Without it (legacy), instantiation rejects them, with
//! Wasmer's error, as in the released VM: the import object only provides functions.
//!
//! Imports are not limited by count, only through `MAX_FUNCTIONS`. Import signatures and unknown
//! hooks: `import_signature_test.rs`.

mod common;

use common::{assert_rejected, compile_under_every_opcode_version as compile};
use multiversx_chain_vm_executor::CodedError;
use multiversx_chain_vm_executor::{
    CompilationOptionsLegacy, ExecutorLegacy, InstanceConfig, MAX_FUNCTIONS, VMHooksLegacyDefault,
};
use multiversx_chain_vm_executor_wasmer::WasmerExecutor;

const ONLY_FUNCTION_IMPORTS: &str = "only function imports are allowed in smart contracts";

/// Asserts that a module with a non-function import is rejected: by the prepass with
/// `disallow_non_function_imports`, by instantiation without it (`expected_legacy`).
fn assert_non_function_import_rejected(wat: &str, expected_legacy: &str) {
    let wasm = wat::parse_bytes(wat.as_bytes()).unwrap();
    for (disallow_non_function_imports, expected) in
        [(true, ONLY_FUNCTION_IMPORTS), (false, expected_legacy)]
    {
        let mut executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
        executor
            .set_instance_config(InstanceConfig {
                disallow_non_function_imports,
                ..InstanceConfig::default()
            })
            .unwrap();
        let options = CompilationOptionsLegacy {
            gas_limit: 1_000_000,
            opcode_trace: false,
        };
        let err = executor
            .new_instance(&wasm, &options)
            .err()
            .unwrap()
            .legacy_message();
        assert_eq!(
            err, expected,
            "disallow_non_function_imports: {disallow_non_function_imports}"
        );
    }
}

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
    assert_non_function_import_rejected(
        &with_imports(r#"(import "env" "table" (table 1 1 funcref))"#),
        r#"Error while importing "env"."table": unknown import. Expected Table(TableType { ty: FuncRef, minimum: 1, maximum: Some(1) })"#,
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
    assert_non_function_import_rejected(
        wat,
        r#"Error while importing "env"."memory": unknown import. Expected Memory(MemoryType { minimum: 1 pages, maximum: Some(1 pages), shared: false })"#,
    );
}

#[test]
fn global_import_is_rejected() {
    assert_non_function_import_rejected(
        &with_imports(r#"(import "env" "g" (global i32))"#),
        r#"Error while importing "env"."g": unknown import. Expected Global(GlobalType { ty: I32, mutability: Const })"#,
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

/// The link errors of imports have codes of their own; their legacy message is Wasmer's.
#[test]
fn link_errors_of_imports_have_their_codes() {
    let mut executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
    executor
        .set_instance_config(InstanceConfig::default())
        .unwrap();
    let options = CompilationOptionsLegacy {
        gas_limit: 1_000_000,
        opcode_trace: false,
    };
    for (import, code, short) in [
        (
            r#"(import "env" "noSuchHook" (func))"#,
            307,
            "could not create wasmer instance: unknown import",
        ),
        (
            r#"(import "env" "getGasLeft" (func (param i32)))"#,
            308,
            "could not create wasmer instance: import signature mismatch",
        ),
    ] {
        let wat = with_imports(import);
        let wasm = wat::parse_bytes(wat.as_bytes()).unwrap();
        let err = executor.new_instance(&wasm, &options).err().unwrap();
        assert_eq!(err.code().as_u32(), code);
        assert_eq!(err.short_message().to_string(), short);
        assert!(err.legacy_message().starts_with("Error while importing"));
    }
}
