//! The error of a module that fails to compile (`InstanceConfig::centralized_errors`).
//! Singlepass compiles the functions in parallel, and when several fail, which error it returns
//! depends on the threads. With the flag, every compilation failure, a panic of the compiler
//! included, is the one error `COMPILATION_FAILED`. Without it, the compiler's own error comes
//! back, as it always did. The errors of the prepass are deterministic and are kept either way.

use multiversx_chain_vm_executor::CodedError;
use multiversx_chain_vm_executor::{
    COMPILATION_FAILED, CompilationOptionsLegacy, ExecutorLegacy, InstanceConfig,
    MAX_MEMORY_GROW_INSTRUCTIONS, VMHooksLegacyDefault,
};
use multiversx_chain_vm_executor_wasmer::WasmerExecutor;
use std::panic::{AssertUnwindSafe, catch_unwind};
use wasmer::{Features, Module, Singlepass, Store, Universal};
use wat::parse_bytes as wat2wasm;

const OPTIONS: CompilationOptionsLegacy = CompilationOptionsLegacy {
    gas_limit: 1_000_000,
    opcode_trace: false,
};

fn compile_with(wat: &str, config: InstanceConfig) -> Result<(), String> {
    let mut executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
    executor.set_instance_config(config).unwrap();
    let wasm = wat2wasm(wat.as_bytes()).unwrap();
    executor
        .new_instance(&wasm, &OPTIONS)
        .map(|_| ())
        .map_err(|e| e.legacy_message())
}

fn compile(wat: &str, centralized_errors: bool) -> Result<(), String> {
    compile_with(
        wat,
        InstanceConfig {
            centralized_errors,
            ..InstanceConfig::default()
        },
    )
}

/// The error of bare Singlepass (no middleware), with the features of the executor's engine.
fn singlepass_error(wat: &str) -> String {
    let mut features = Features::default();
    features.multi_value(false);
    let store = Store::new(
        &Universal::new(Singlepass::default())
            .features(features)
            .engine(),
    );
    let wasm = wat2wasm(wat.as_bytes()).unwrap();
    Module::from_binary(&store, &wasm).unwrap_err().to_string()
}

/// A module with the type `$t` (no params, an `i32` result) for type-index block types, and these
/// functions.
fn module(functions: &str) -> String {
    format!(
        "(module (type $t (func (result i32))) (memory 1) (export \"memory\" (memory 0))
           (func (export \"init\"))
           {functions})"
    )
}

// Singlepass has no multi-value: a block type that is a type index is refused by the code
// generator, with an error that names the operator.
const BLOCK: &str = "(func (drop (block (type $t) (i32.const 1))))";
const LOOP: &str = "(func (drop (loop (type $t) (i32.const 1))))";
const IF: &str =
    "(func (drop (if (type $t) (i32.const 1) (then (i32.const 1)) (else (i32.const 2)))))";

/// 60 functions, each refused by the code generator with an error of its own operator.
fn many_failing_functions() -> String {
    let refused = [BLOCK, LOOP, IF];
    (0..60)
        .map(|i| refused[i % 3])
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn every_compilation_failure_is_the_same_error() {
    for wat in [
        module(BLOCK),
        module(&many_failing_functions()),
        // a validation error
        module("(func (drop (i64.add (i32.const 1) (i32.const 2))))"),
    ] {
        for _ in 0..20 {
            assert_eq!(compile(&wat, true).unwrap_err(), COMPILATION_FAILED);
        }
    }
}

#[test]
fn a_panic_of_the_compiler_is_the_same_error() {
    // Singlepass panics on the trampoline of an import with a reference type (wasmer #5309);
    // with `value_type_whitelist` the prepass refuses it first, so it is off here
    let wat = r#"(module
      (import "env" "bigIntNew" (func (param externref)))
      (memory 1) (export "memory" (memory 0))
      (func (export "init")))"#;
    let config = InstanceConfig {
        value_type_whitelist: false,
        ..InstanceConfig::default()
    };
    let without = catch_unwind(AssertUnwindSafe(|| compile_with(wat, config.clone())));
    assert!(
        without.is_err(),
        "the compiler no longer panics: pick another module"
    );
    let error = compile_with(
        wat,
        InstanceConfig {
            centralized_errors: true,
            ..config
        },
    )
    .unwrap_err();
    assert_eq!(error, COMPILATION_FAILED);
}

#[test]
fn without_the_flag_the_compiler_error_is_returned_as_it_is() {
    let wat = module(BLOCK);
    let error = compile(&wat, false).unwrap_err();
    assert!(
        error.contains("Block: multi-value returns not yet implemented"),
        "unexpected error: {error}"
    );
    assert_eq!(error, singlepass_error(&wat));
}

#[test]
fn the_errors_of_the_prepass_are_kept() {
    let grows = format!(
        "(func {})",
        "(drop (memory.grow (i32.const 0))) ".repeat(MAX_MEMORY_GROW_INSTRUCTIONS + 1)
    );
    for centralized_errors in [false, true] {
        let error = compile(&module(&grows), centralized_errors).unwrap_err();
        assert!(
            error.contains("memory.grow limit exceeded"),
            "unexpected error: {error}"
        );
    }
}

#[test]
fn a_module_that_compiles_is_not_affected() {
    compile(
        &module("(func (drop (block (result i32) (i32.const 1))))"),
        true,
    )
    .unwrap();
}
