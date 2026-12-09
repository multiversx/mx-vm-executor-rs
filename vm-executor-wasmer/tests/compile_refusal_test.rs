//! The error of a module that fails to compile. Singlepass compiles the functions in parallel, and
//! when several fail, which error it returns depends on the threads: every compilation failure, a
//! panic of the compiler included, is the one error `CompilationFailed`. The errors of the
//! prepass, which are deterministic, come first and are kept.

use multiversx_chain_vm_executor::{
    CompilationOptionsLegacy, ExecutorLegacy, MAX_MEMORY_GROW_INSTRUCTIONS, VMHooksLegacyDefault,
};
use multiversx_chain_vm_executor_wasmer::WasmerExecutor;
use wat::parse_bytes as wat2wasm;

const COMPILATION_FAILED: &str = "could not create wasmer instance: compilation failed";

const OPTIONS: CompilationOptionsLegacy = CompilationOptionsLegacy {
    gas_limit: 1_000_000,
    opcode_trace: false,
};

fn compile(wat: &str) -> Result<(), String> {
    let executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
    let wasm = wat2wasm(wat.as_bytes()).unwrap();
    executor
        .new_instance(&wasm, &OPTIONS)
        .map(|_| ())
        .map_err(|e| e.to_string())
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
            assert_eq!(compile(&wat).unwrap_err(), COMPILATION_FAILED);
        }
    }
}

#[test]
fn the_errors_of_the_prepass_are_kept() {
    let grows = format!(
        "(func {})",
        "(drop (memory.grow (i32.const 0))) ".repeat(MAX_MEMORY_GROW_INSTRUCTIONS + 1)
    );
    let error = compile(&module(&grows)).unwrap_err();
    assert!(
        error.contains("too many memory grow instructions"),
        "unexpected error: {error}"
    );
}

#[test]
fn a_module_that_compiles_is_not_affected() {
    compile(&module("(func (drop (block (result i32) (i32.const 1))))")).unwrap();
}
