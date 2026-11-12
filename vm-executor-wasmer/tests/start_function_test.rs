//! A WebAssembly start function (section id 8) is invoked by the engine as
//! part of instantiation, i.e. inside `wasmer::Instance::new`, before any
//! exported function can be called and before the host has an active instance
//! registered. Allowing it would let guest code run during instantiation,
//! which breaks metering/breakpoint accounting on the host side and makes
//! results depend on warm-vs-cold instance state (a warm `reset()` does not
//! re-run the start function). The executor must therefore reject such modules
//! after compilation but before instantiation.

use multiversx_chain_vm_executor_wasmer::BasicExecutorService;
use multiversx_chain_vm_executor_wasmer::executor_interface::{
    CompilationOptionsLegacy, ExecutorService, InstanceLegacy, VMHooksLegacyDefault,
};
use wasmer::wat2wasm;

const COMPILATION_OPTIONS: CompilationOptionsLegacy = CompilationOptionsLegacy {
    gas_limit: 1_000_000,
    unmetered_locals: 0,
    max_memory_grow: 0,
    max_memory_grow_delta: 0,
    opcode_trace: false,
    metering: false,
    runtime_breakpoints: false,
    disallow_start_function: true,
};

/// Module with a start function that writes a marker to linear memory. If the
/// start function were allowed to run, address 0 would hold the marker before
/// instantiation returns.
const START_FUNCTION_WAT: &str = r#"
(module
  (func $start
    (i32.store8 (i32.const 0) (i32.const 42)))
  (start $start)
  (func $init)
  (memory $memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))
"#;

/// Same module without the start section: it must still instantiate cleanly,
/// so the check does not reject ordinary contracts.
const NO_START_FUNCTION_WAT: &str = r#"
(module
  (func $start
    (i32.store8 (i32.const 0) (i32.const 42)))
  (func $init)
  (memory $memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))
"#;

fn options_disallowing(disallow_start_function: bool) -> CompilationOptionsLegacy {
    CompilationOptionsLegacy {
        disallow_start_function,
        ..COMPILATION_OPTIONS
    }
}

fn try_new_instance(
    wat: &str,
    options: &CompilationOptionsLegacy,
) -> Result<Box<dyn InstanceLegacy>, String> {
    let wasm_bytes = wat2wasm(wat.as_bytes()).unwrap();
    let service = BasicExecutorService::new();
    let executor = service
        .new_executor(Box::new(VMHooksLegacyDefault))
        .unwrap();
    executor
        .new_instance(&wasm_bytes, options)
        .map_err(|err| err.to_string())
}

#[test]
fn start_function_is_rejected_when_verification_is_on() {
    let err = try_new_instance(START_FUNCTION_WAT, &options_disallowing(true))
        .err()
        .expect("instantiation must fail for a module with a start function");
    assert!(
        err.contains("start function is not allowed"),
        "unexpected error: {err:?}"
    );
}

#[test]
fn module_without_start_function_is_accepted() {
    let instance = try_new_instance(NO_START_FUNCTION_WAT, &options_disallowing(true))
        .expect("a module without a start function must instantiate");

    // Instantiation must not have run any guest code: the marker that the
    // start function would have written is absent.
    assert_eq!(instance.memory_load(0, 1).unwrap(), [0]);
}

#[test]
fn start_function_is_allowed_when_verification_is_off() {
    // With the flag disabled the executor keeps its previous behaviour: the
    // start function is accepted and runs during instantiation, writing its
    // marker to linear memory.
    let instance = try_new_instance(START_FUNCTION_WAT, &options_disallowing(false))
        .expect("with verification off, a start function must be allowed");
    assert_eq!(instance.memory_load(0, 1).unwrap(), [42]);
}
