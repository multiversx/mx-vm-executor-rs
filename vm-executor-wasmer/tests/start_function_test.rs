//! A WebAssembly start function (section id 8) is invoked by the engine as
//! part of instantiation, i.e. inside `wasmer::Instance::new`, before any
//! exported function can be called and before the host has an active instance
//! registered. Allowing it would let guest code run during instantiation,
//! which breaks metering/breakpoint accounting on the host side and makes
//! results depend on warm-vs-cold instance state (a warm `reset()` does not
//! re-run the start function). When `InstanceConfig::disallow_start_function`
//! is set, the executor rejects such modules from the raw bytes, before
//! compilation. A cached module is not checked again; the cache is refused
//! instead when it was compiled under a different instance config.

use multiversx_chain_vm_executor::{
    CompilationOptionsLegacy, ExecutorLegacy, InstanceConfig, InstanceLegacy, VMHooksLegacyDefault,
};
use multiversx_chain_vm_executor_wasmer::WasmerExecutor;
use wasmer::wat2wasm;

const COMPILATION_OPTIONS: CompilationOptionsLegacy = CompilationOptionsLegacy {
    gas_limit: 1_000_000,
    unmetered_locals: 0,
    max_memory_grow: 0,
    max_memory_grow_delta: 0,
    opcode_trace: false,
    metering: false,
    runtime_breakpoints: false,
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

const START_FUNCTION_NOT_ALLOWED: &str = "start function is not allowed";

fn new_executor(disallow_start_function: bool) -> WasmerExecutor {
    let mut executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
    set_disallow_start_function(&mut executor, disallow_start_function);
    executor
}

fn set_disallow_start_function(executor: &mut WasmerExecutor, disallow_start_function: bool) {
    executor
        .set_instance_config(InstanceConfig {
            disallow_start_function,
            ..InstanceConfig::default()
        })
        .unwrap();
}

fn try_new_instance(
    executor: &WasmerExecutor,
    wat: &str,
) -> Result<Box<dyn InstanceLegacy>, String> {
    let wasm_bytes = wat2wasm(wat.as_bytes()).unwrap();
    executor
        .new_instance(&wasm_bytes, &COMPILATION_OPTIONS)
        .map_err(|err| err.to_string())
}

#[test]
fn start_function_is_rejected_when_disallowed() {
    let executor = new_executor(true);
    let err = try_new_instance(&executor, START_FUNCTION_WAT)
        .err()
        .expect("instantiation must fail for a module with a start function");
    assert!(
        err.contains(START_FUNCTION_NOT_ALLOWED),
        "unexpected error: {err:?}"
    );
}

#[test]
fn module_without_start_function_is_accepted() {
    let executor = new_executor(true);
    let instance = try_new_instance(&executor, NO_START_FUNCTION_WAT)
        .expect("a module without a start function must instantiate");

    // Instantiation must not have run any guest code: the marker that the
    // start function would have written is absent.
    assert_eq!(instance.memory_load(0, 1).unwrap(), [0]);
}

#[test]
fn start_function_is_allowed_when_not_disallowed() {
    // With the flag off the executor keeps its previous behaviour: the start
    // function is accepted and runs during instantiation, writing its marker
    // to linear memory.
    let executor = new_executor(false);
    let instance = try_new_instance(&executor, START_FUNCTION_WAT)
        .expect("with the flag off, a start function must be allowed");
    assert_eq!(instance.memory_load(0, 1).unwrap(), [42]);
}

#[test]
fn cache_from_before_start_function_flag_change_is_rejected() {
    // Compile with the flag off, as a node would have before activation, and
    // keep the serialized artifact.
    let mut executor = new_executor(false);
    let instance = try_new_instance(&executor, START_FUNCTION_WAT).unwrap();
    let cache_bytes = instance.cache().unwrap();
    drop(instance);

    // The module is not checked again, but the cache records the config it was
    // compiled under, and refuses it under another one (the same as for the
    // opcode version and the reference types).
    set_disallow_start_function(&mut executor, true);
    let err = executor
        .new_instance_from_cache(&cache_bytes, &COMPILATION_OPTIONS)
        .err()
        .expect("a module cached before the flag change must be refused")
        .to_string();
    assert!(
        err.contains("different instance config"),
        "unexpected error: {err:?}"
    );

    // Under the config it was compiled with, it still loads.
    set_disallow_start_function(&mut executor, false);
    let instance = executor
        .new_instance_from_cache(&cache_bytes, &COMPILATION_OPTIONS)
        .unwrap();
    assert_eq!(instance.memory_load(0, 1).unwrap(), [42]);
}
