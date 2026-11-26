//! An instance records the instance config it was compiled under. It may only be used under that
//! same config:
//!
//! * `reset` (warm-instance reuse) fails once the executor's config has changed;
//! * `cache` stores the config next to the serialized module, and `new_instance_from_cache`
//!   refuses an entry whose config is not the executor's current one.
//!
//! On either failure the Go host falls back to compiling the contract again.

use multiversx_chain_vm_executor::CodedError;
use multiversx_chain_vm_executor::{
    CompilationOptionsLegacy, ExecutorLegacy, InstanceConfig, InstanceLegacy, OpcodeVersion,
    StackModelVersion, VMHooksLegacyDefault,
};
use multiversx_chain_vm_executor_wasmer::WasmerExecutor;
use wat::parse_bytes as wat2wasm;

const COMPILATION_OPTIONS: CompilationOptionsLegacy = CompilationOptionsLegacy {
    gas_limit: 1_000_000,
    opcode_trace: false,
};

const WAT: &str = r#"
(module
  (memory (export "memory") 1)
  (func (export "init")
    (drop (i32.add (i32.const 1) (i32.const 2)))))
"#;

const CONFIG_CHANGED: &str = "instance config changed";
const CACHE_CONFIG_MISMATCH: &str = "different instance config";

fn base_config() -> InstanceConfig {
    let mut config = InstanceConfig::default();
    config.opcode_cost.opcode_i32add = 3;
    config.local_allocate_cost = 5;
    config
}

/// Every kind of change to the config, one field at a time.
fn changed_configs() -> Vec<(&'static str, InstanceConfig)> {
    let base = base_config();
    vec![
        (
            "opcode_version",
            InstanceConfig {
                opcode_version: OpcodeVersion::V1_1,
                ..base.clone()
            },
        ),
        (
            "disallow_start_function",
            InstanceConfig {
                disallow_start_function: true,
                ..base.clone()
            },
        ),
        (
            "disallow_ref_params",
            InstanceConfig {
                disallow_ref_params: true,
                ..base.clone()
            },
        ),
        (
            "disallow_float_declarations",
            InstanceConfig {
                disallow_float_declarations: true,
                ..base.clone()
            },
        ),
        (
            "disallow_v128_declarations",
            InstanceConfig {
                disallow_v128_declarations: true,
                ..base.clone()
            },
        ),
        (
            "disallow_text_format",
            InstanceConfig {
                disallow_text_format: true,
                ..base.clone()
            },
        ),
        (
            "stack_model_version",
            InstanceConfig {
                stack_model_version: StackModelVersion::V1_0,
                ..base.clone()
            },
        ),
        (
            "centralized_errors",
            InstanceConfig {
                centralized_errors: true,
                ..base.clone()
            },
        ),
        (
            "disallow_non_function_imports",
            InstanceConfig {
                disallow_non_function_imports: true,
                ..base.clone()
            },
        ),
        (
            "meter_locals_per_function",
            InstanceConfig {
                meter_locals_per_function: true,
                ..base.clone()
            },
        ),
        (
            "unmetered_locals",
            InstanceConfig {
                unmetered_locals: base.unmetered_locals + 1,
                ..base.clone()
            },
        ),
        (
            "max_memory_grow",
            InstanceConfig {
                max_memory_grow: base.max_memory_grow + 1,
                ..base.clone()
            },
        ),
        (
            "max_memory_grow_delta",
            InstanceConfig {
                max_memory_grow_delta: base.max_memory_grow_delta + 1,
                ..base.clone()
            },
        ),
        ("opcode_cost (opcode cost)", {
            let mut config = base.clone();
            config.opcode_cost.opcode_i32add += 1;
            config
        }),
        (
            "local_allocate_cost",
            InstanceConfig {
                local_allocate_cost: base.local_allocate_cost + 1,
                ..base.clone()
            },
        ),
    ]
}

fn new_executor(config: InstanceConfig) -> WasmerExecutor {
    let mut executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
    executor.set_instance_config(config).unwrap();
    executor
}

fn new_instance(executor: &WasmerExecutor) -> Box<dyn InstanceLegacy> {
    let wasm_bytes = wat2wasm(WAT.as_bytes()).unwrap();
    executor
        .new_instance(&wasm_bytes, &COMPILATION_OPTIONS)
        .unwrap()
}

fn load_from_cache(
    executor: &WasmerExecutor,
    cache_bytes: &[u8],
) -> Result<Box<dyn InstanceLegacy>, String> {
    executor
        .new_instance_from_cache(cache_bytes, &COMPILATION_OPTIONS)
        .map_err(|err| err.legacy_message())
}

fn assert_err_contains<T>(result: Result<T, String>, expected: &str, context: &str) {
    match result {
        Ok(_) => panic!("{context}: expected an error containing {expected:?}"),
        Err(err) => assert!(err.contains(expected), "{context}: unexpected error {err}"),
    }
}

#[test]
fn equal_configs_encode_equally() {
    assert_eq!(base_config().encode(), base_config().encode());
    for (name, changed) in changed_configs() {
        assert_ne!(changed, base_config(), "{name}");
        assert_ne!(changed.encode(), base_config().encode(), "{name}");
    }
}

#[test]
fn reset_succeeds_while_config_unchanged() {
    let executor = new_executor(base_config());
    let instance = new_instance(&executor);
    instance.call("init").unwrap();
    instance.reset().unwrap();
    instance.call("init").unwrap();
}

#[test]
fn reset_fails_after_config_change() {
    for (name, changed) in changed_configs() {
        let mut executor = new_executor(base_config());
        let instance = new_instance(&executor);

        executor.set_instance_config(changed).unwrap();
        assert_err_contains(
            instance.reset().map_err(|err| err.legacy_message()),
            CONFIG_CHANGED,
            name,
        );

        // equality, not history: setting the same config again makes the instance valid again
        executor.set_instance_config(base_config()).unwrap();
        instance.reset().unwrap();
    }
}

#[test]
fn cache_round_trip_under_same_config() {
    let executor = new_executor(base_config());
    let cache_bytes = new_instance(&executor).cache().unwrap();

    let instance = load_from_cache(&executor, &cache_bytes).unwrap();
    instance.call("init").unwrap();
    instance.reset().unwrap();

    // a cached instance caches to the same bytes again
    assert_eq!(instance.cache().unwrap(), cache_bytes);
}

#[test]
fn cache_rejected_after_config_change() {
    for (name, changed) in changed_configs() {
        let mut executor = new_executor(base_config());
        let cache_bytes = new_instance(&executor).cache().unwrap();

        executor.set_instance_config(changed).unwrap();
        assert_err_contains(
            load_from_cache(&executor, &cache_bytes),
            CACHE_CONFIG_MISMATCH,
            name,
        );

        executor.set_instance_config(base_config()).unwrap();
        load_from_cache(&executor, &cache_bytes).unwrap();
    }
}

/// The cache records the config the instance was compiled under, not the executor's config at
/// the time `cache` is called.
#[test]
fn cache_records_the_instance_config_not_the_current_one() {
    let (_, changed) = changed_configs().pop().unwrap();
    let mut executor = new_executor(base_config());
    let instance = new_instance(&executor);

    executor.set_instance_config(changed).unwrap();
    let cache_bytes = instance.cache().unwrap();
    assert_err_contains(
        load_from_cache(&executor, &cache_bytes),
        CACHE_CONFIG_MISMATCH,
        "cached after the change",
    );

    executor.set_instance_config(base_config()).unwrap();
    load_from_cache(&executor, &cache_bytes).unwrap();
}

/// A cached instance is subject to the same check on reset as a compiled one.
#[test]
fn cached_instance_reset_fails_after_config_change() {
    let (name, changed) = changed_configs().remove(0);
    let mut executor = new_executor(base_config());
    let cache_bytes = new_instance(&executor).cache().unwrap();
    let instance = load_from_cache(&executor, &cache_bytes).unwrap();

    executor.set_instance_config(changed).unwrap();
    assert_err_contains(
        instance.reset().map_err(|err| err.legacy_message()),
        CONFIG_CHANGED,
        name,
    );
}

#[test]
fn cache_without_valid_header_rejected() {
    let executor = new_executor(base_config());
    let cache_bytes = new_instance(&executor).cache().unwrap();

    // no magic: also what a cache entry from before the header existed looks like
    assert_err_contains(
        load_from_cache(&executor, &cache_bytes[8..]),
        "no instance config header",
        "missing magic",
    );
    assert_err_contains(
        load_from_cache(&executor, &cache_bytes[..10]),
        "truncated",
        "truncated length",
    );
    assert_err_contains(
        load_from_cache(&executor, &cache_bytes[..20]),
        "truncated",
        "truncated config",
    );
    assert_err_contains(
        load_from_cache(&executor, &[]),
        "no instance config header",
        "empty",
    );
}

/// Wasmer only deserializes a module at a 16-byte aligned address. The header keeps an aligned
/// buffer aligned; a misaligned one is copied.
#[test]
fn cache_loads_from_misaligned_buffer() {
    let executor = new_executor(base_config());
    let cache_bytes = new_instance(&executor).cache().unwrap();

    let mut buffer = vec![0u8; cache_bytes.len() + 1];
    let offset = if (buffer.as_ptr() as usize).is_multiple_of(2) {
        1
    } else {
        0
    };
    buffer[offset..offset + cache_bytes.len()].copy_from_slice(&cache_bytes);
    let misaligned = &buffer[offset..offset + cache_bytes.len()];

    let instance = load_from_cache(&executor, misaligned).unwrap();
    instance.call("init").unwrap();
}
