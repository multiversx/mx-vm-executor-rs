//! Conformance of the error messages of the executor.
//!
//! The VM can put the executor's error text in consensus-visible output: a contract that deploys
//! another contract gets it as the failure message, and an async callback can store it. So the
//! messages must stay exactly the same across implementations, unless a flag changes them.
//!
//! This test runs the corpus in `error_conformance/` (the same modules are deployed by the scenario
//! tests of the Go VM and of the SDK) under the two instance configs of the VM, with
//! `VMHardeningV1Flag` off (`legacy`) and on (`hardened`), and compares every result with
//! `golden/error_messages.txt`.
//!
//! To record the golden file from the current implementation: `BLESS=1 cargo test --test
//! error_conformance_test`.

use std::fmt::Write;

use multiversx_chain_vm_executor::{
    BreakpointValueLegacy, CompilationOptionsLegacy, ExecutorLegacy, InstanceConfig,
    InstanceLegacy, OpcodeCost, OpcodeVersion, StackModelVersion, VMHooksLegacyDefault,
};
use multiversx_chain_vm_executor_wasmer::WasmerExecutor;

const GOLDEN_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/golden/error_messages.txt"
);

// The corpus, from the WebAssembly text files in `error_conformance/`. The same files, and the same
// code, are in mx-sdk-rs (`contracts/feature-tests/executor-errors-features`), which deploys them on
// the Go VM and on a chain simulator.

macro_rules! wat_file {
    ($name:literal) => {
        include_str!(concat!("error_conformance/", $name, ".wat"))
    };
}

/// Assembles `text`, without the name section.
fn wat(text: &str) -> Vec<u8> {
    strip_name_section(&wat_with_names(text))
}

/// Assembles `text`, with the name section.
fn wat_with_names(text: &str) -> Vec<u8> {
    wat::parse_str(text).unwrap()
}

/// Removes the custom section `name` from a binary module.
fn strip_name_section(wasm: &[u8]) -> Vec<u8> {
    fn read_leb(bytes: &[u8], pos: &mut usize) -> usize {
        let mut result = 0;
        let mut shift = 0;
        loop {
            let byte = bytes[*pos];
            *pos += 1;
            result |= ((byte & 0x7f) as usize) << shift;
            if byte & 0x80 == 0 {
                return result;
            }
            shift += 7;
        }
    }

    const HEADER_LEN: usize = 8;
    let mut out = wasm[..HEADER_LEN].to_vec();
    let mut pos = HEADER_LEN;
    while pos < wasm.len() {
        let start = pos;
        let id = wasm[pos];
        pos += 1;
        let size = read_leb(wasm, &mut pos);
        let content_start = pos;
        pos += size;
        if id == 0 {
            let mut name_pos = content_start;
            let name_len = read_leb(wasm, &mut name_pos);
            if &wasm[name_pos..name_pos + name_len] == b"name" {
                continue;
            }
        }
        out.extend_from_slice(&wasm[start..pos]);
    }
    out
}

/// The modules that are deployed, by name.
fn deploy_modules() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("valid", wat(wat_file!("valid"))),
        // the same module, as text: the VM assembled text before VMHardeningV1Flag
        ("not_binary", wat_file!("valid").as_bytes().to_vec()),
        // a type section cut short
        ("malformed", b"\0asm\x01\0\0\0\x01\x05\x01\x60".to_vec()),
        // a section id that does not exist
        ("unknown_section", b"\0asm\x01\0\0\0\x20\0".to_vec()),
        ("start_function", wat(wat_file!("start_function"))),
        ("float_op", wat(wat_file!("float_op"))),
        ("float_param", wat(wat_file!("float_param"))),
        ("ref_param", wat(wat_file!("ref_param"))),
        ("no_memory", wat(wat_file!("no_memory"))),
        ("memory_too_large", wat(wat_file!("memory_too_large"))),
        ("import_memory", wat(wat_file!("import_memory"))),
        ("table_no_max", wat(wat_file!("table_no_max"))),
        ("unknown_import", wat(wat_file!("unknown_import"))),
        (
            "unknown_import_module",
            wat(wat_file!("unknown_import_module")),
        ),
        (
            "import_wrong_signature",
            wat(wat_file!("import_wrong_signature")),
        ),
        ("invalid_export_name_pipe", wat(wat_file!("invalid_export_name_pipe"))),
        (
            "invalid_export_name_dash",
            wat(wat_file!("invalid_export_name_dash")),
        ),
        ("memory_grow_limit", wat(wat_file!("memory_grow_limit"))),
        ("memory_grow_count", wat(wat_file!("memory_grow_count"))),
        ("validation_error", wat(wat_file!("validation_error"))),
        ("deep_blocks", wat(wat_file!("deep_blocks"))),
        (
            "endpoint_with_params",
            wat(wat_file!("endpoint_with_params")),
        ),
        ("init_traps", wat(wat_file!("init_traps"))),
        (
            "init_traps_named",
            wat_with_names(wat_file!("init_traps_named")),
        ),
    ]
}

/// A valid contract whose endpoints fail at run time.
fn runtime_module() -> Vec<u8> {
    wat(wat_file!("runtime"))
}

/// The endpoints of the runtime module that are called, and one that does not exist.
const RUNTIME_ENDPOINTS: &[&str] = &[
    "ok",
    "trap_unreachable",
    "trap_div_zero",
    "trap_out_of_bounds",
    "infinite_loop",
    "deep_recursion",
    "signal_error",
    "no_such_endpoint",
];

const OPTIONS: CompilationOptionsLegacy = CompilationOptionsLegacy {
    gas_limit: 10_000_000,
    opcode_trace: false,
};

/// The config of the VM, `makeInstanceConfig` in the Go VM, with the values of the mainnet gas
/// schedule. The opcode costs only need to make loops and calls cost something, so that running
/// out of gas is possible; their values do not change any message.
fn instance_config(hardened: bool) -> InstanceConfig {
    let legacy = InstanceConfig {
        opcode_version: OpcodeVersion::V1_0,
        opcode_cost: OpcodeCost {
            opcode_block: 1,
            opcode_br: 1,
            opcode_brif: 1,
            opcode_call: 1,
            opcode_loop: 1,
            opcode_drop: 1,
            opcode_i32const: 1,
            ..OpcodeCost::default()
        },
        unmetered_locals: 100,
        local_allocate_cost: 5,
        max_memory_grow: 8,
        max_memory_grow_delta: 10,
        stack_model_version: StackModelVersion::Unconstrained,
        ..InstanceConfig::default()
    };
    if !hardened {
        return legacy;
    }
    InstanceConfig {
        opcode_version: OpcodeVersion::V1_1,
        disallow_start_function: true,
        disallow_ref_params: true,
        disallow_v128_declarations: true,
        disallow_float_declarations: true,
        disallow_text_format: true,
        meter_locals_per_function: true,
        stack_model_version: StackModelVersion::V1_0,
        uniform_compile_error: true,
        ..legacy
    }
}

fn new_executor(hardened: bool) -> WasmerExecutor {
    let mut executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
    executor
        .set_instance_config(instance_config(hardened))
        .unwrap();
    executor
}

/// An error message, on one line. A long message (a trace with many frames) is cut after its
/// first lines, with the number of lines.
fn message(text: impl ToString) -> String {
    const MAX_LINES: usize = 4;
    let text = text.to_string();
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() <= MAX_LINES {
        return format!("{text:?}");
    }
    let head = lines[..MAX_LINES].join("\n");
    format!("{head:?} ... ({} lines)", lines.len())
}

/// Runs `f`, and records a panic as the C API reports it (`panic: {payload}`).
fn catch_panic(f: impl FnOnce() -> String) -> String {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(result) => result,
        Err(payload) => {
            let text = payload
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            format!("panic {}", message(text))
        }
    }
}

fn call_result(instance: &dyn InstanceLegacy, endpoint: &str) -> String {
    instance.set_points_used(0).unwrap();
    instance
        .set_breakpoint_value(BreakpointValueLegacy::None)
        .unwrap();
    match instance.call(endpoint) {
        Ok(()) => "ok".to_string(),
        Err(err) => format!(
            "error {}, breakpoint {:?}",
            message(err),
            instance.get_breakpoint_value().unwrap()
        ),
    }
}

fn record_deploys(out: &mut String, hardened: bool) {
    let executor = new_executor(hardened);
    for (name, wasm) in deploy_modules() {
        let result = catch_panic(|| match executor.new_instance(&wasm, &OPTIONS) {
            Err(err) => format!("new_instance error {}", message(err)),
            Ok(instance) => format!("new_instance ok, init {}", call_result(&*instance, "init")),
        });
        writeln!(out, "deploy {name}: {result}").unwrap();
    }
}

fn record_runtime(out: &mut String, hardened: bool) {
    let executor = new_executor(hardened);
    let instance = executor.new_instance(&runtime_module(), &OPTIONS).unwrap();
    for endpoint in RUNTIME_ENDPOINTS {
        let result = call_result(&*instance, endpoint);
        writeln!(out, "call {endpoint}: {result}").unwrap();
    }
}

fn record_cache(out: &mut String, hardened: bool) {
    let mut executor = new_executor(hardened);
    let instance = executor.new_instance(&runtime_module(), &OPTIONS).unwrap();
    let cache = instance.cache().unwrap();

    let mut corrupted = cache.clone();
    let last = corrupted.len() - 1;
    corrupted[last / 2] ^= 0xff;
    let cases: &[(&str, &[u8])] = &[
        ("same_config", &cache),
        ("empty", &[]),
        ("truncated", &cache[..8]),
        ("module_only_half", &cache[..cache.len() / 2]),
        ("corrupted_byte", &corrupted),
    ];
    for (name, bytes) in cases {
        let result = catch_panic(|| match executor.new_instance_from_cache(bytes, &OPTIONS) {
            Ok(_) => "ok".to_string(),
            Err(err) => format!("error {}", message(err)),
        });
        writeln!(out, "from_cache {name}: {result}").unwrap();
    }

    executor
        .set_instance_config(instance_config(!hardened))
        .unwrap();
    let result = match executor.new_instance_from_cache(&cache, &OPTIONS) {
        Ok(_) => "ok".to_string(),
        Err(err) => format!("error {}", message(err)),
    };
    writeln!(out, "from_cache other_config: {result}").unwrap();

    let result = match instance.reset() {
        Ok(()) => "ok".to_string(),
        Err(err) => format!("error {}", message(err)),
    };
    writeln!(out, "reset after config change: {result}").unwrap();
}

fn record_all() -> String {
    let mut out = String::new();
    for hardened in [false, true] {
        let config = if hardened { "hardened" } else { "legacy" };
        writeln!(out, "== {config}").unwrap();
        record_deploys(&mut out, hardened);
        record_runtime(&mut out, hardened);
        record_cache(&mut out, hardened);
        writeln!(out).unwrap();
    }
    out
}

#[test]
fn error_messages_match_golden() {
    let actual = record_all();
    if std::env::var_os("BLESS").is_some() {
        std::fs::write(GOLDEN_PATH, &actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(GOLDEN_PATH).unwrap();
    for (expected_line, actual_line) in expected.lines().zip(actual.lines()) {
        assert_eq!(actual_line, expected_line);
    }
    assert_eq!(actual, expected);
}
