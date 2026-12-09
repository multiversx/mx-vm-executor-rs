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
    features.simd(false);
    let store = Store::new(
        &Universal::new(Singlepass::default())
            .features(features)
            .engine(),
    );
    let wasm = wat2wasm(wat.as_bytes()).unwrap();
    Module::from_binary(&store, &wasm).unwrap_err().to_string()
}

/// A module with these functions.
fn module(functions: &str) -> String {
    format!(
        "(module (memory 1) (export \"memory\" (memory 0))
           (func (export \"init\"))
           {functions})"
    )
}

/// A function that passes the prepass, but that the validator of the compiler refuses.
const INVALID: &str = "(func (drop (i64.add (i32.const 1) (i32.const 2))))";

#[test]
fn every_compilation_failure_is_the_same_error() {
    for wat in [module(INVALID), module(&INVALID.repeat(60))] {
        for _ in 0..20 {
            assert_eq!(compile(&wat, true).unwrap_err(), COMPILATION_FAILED);
        }
    }
}

#[test]
fn without_the_flag_the_compiler_error_is_returned_as_it_is() {
    let wat = module(INVALID);
    let error = compile(&wat, false).unwrap_err();
    assert!(
        error.starts_with("Validation error: type mismatch"),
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
