use multiversx_chain_vm_executor_wasmer::BasicExecutorService;
use multiversx_chain_vm_executor_wasmer::executor_interface::{
    CompilationOptionsLegacy, ExecutorService, InstanceLegacy, VMHooksLegacyDefault,
};
use wasmer::wat2wasm;

const DUMMY_COMPILATION_OPTIONS: CompilationOptionsLegacy = CompilationOptionsLegacy {
    gas_limit: 0,
    unmetered_locals: 0,
    max_memory_grow: 0,
    max_memory_grow_delta: 0,
    opcode_trace: false,
    metering: false,
    runtime_breakpoints: false,
    disallow_start_function: false,
};

pub fn test_instance(wat: &str) -> Box<dyn InstanceLegacy> {
    let wasm_bytes = wat2wasm(wat.as_bytes()).unwrap();
    let service = BasicExecutorService::new();
    let executor = service
        .new_executor(Box::new(VMHooksLegacyDefault))
        .unwrap();
    executor
        .new_instance(&wasm_bytes, &DUMMY_COMPILATION_OPTIONS)
        .unwrap()
}

/// Like [`test_instance`], but with caller-provided compilation options, for
/// tests that need metering headroom or memory growth to be allowed.
pub fn test_instance_with_options(
    wat: &str,
    compilation_options: &CompilationOptionsLegacy,
) -> Box<dyn InstanceLegacy> {
    let wasm_bytes = wat2wasm(wat.as_bytes()).unwrap();
    let service = BasicExecutorService::new();
    let executor = service
        .new_executor(Box::new(VMHooksLegacyDefault))
        .unwrap();
    executor
        .new_instance(&wasm_bytes, compilation_options)
        .unwrap()
}
