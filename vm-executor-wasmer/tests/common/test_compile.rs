use multiversx_chain_vm_executor::{
    CompilationOptionsLegacy, ExecutorLegacy, InstanceConfig, OpcodeVersion, VMHooksLegacyDefault,
};
use multiversx_chain_vm_executor_wasmer::WasmerExecutor;
use wasmer::wat2wasm;

const COMPILE_OPTIONS: CompilationOptionsLegacy = CompilationOptionsLegacy {
    gas_limit: 1_000_000,
    unmetered_locals: 0,
    max_memory_grow: 0,
    max_memory_grow_delta: 0,
    opcode_trace: false,
    metering: false,
    runtime_breakpoints: false,
};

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
pub fn compile_under_every_opcode_version(wat: &str) -> Result<(), String> {
    let wasm = wat2wasm(wat.as_bytes()).unwrap();
    let outcomes: Vec<Result<(), String>> = [OpcodeVersion::V1_0, OpcodeVersion::V1_1]
        .into_iter()
        .map(|version| {
            executor(version)
                .new_instance(&wasm, &COMPILE_OPTIONS)
                .map(|_| ())
                .map_err(|e| e.to_string())
        })
        .collect();
    assert_eq!(outcomes[0], outcomes[1], "the opcode versions disagree");
    outcomes.into_iter().next().unwrap()
}

/// Asserts that compiling fails, with an error containing `expected`.
pub fn assert_rejected(wat: &str, expected: &str) {
    let err = compile_under_every_opcode_version(wat).unwrap_err();
    assert!(err.contains(expected), "expected '{expected}', got: {err}");
}
