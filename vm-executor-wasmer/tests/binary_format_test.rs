//! The format of the contract code, and a prepass that fails closed.
//!
//! Advisory finding: `prepass_module` stopped at bytes it could not parse and returned `Ok`, and
//! `Module::new` (with wasmer's `wat` feature on) assembled WebAssembly text. A contract deployed
//! as text therefore skipped every prepass check (start function, reference types, tables) and
//! was compiled anyway. Text contracts could be deployed on chain this way, so refusing them is
//! behind a flag. Now:
//!
//! * with `disallow_text_format`, anything that does not start with the binary magic and
//!   version 1 is refused;
//! * without it (legacy), text is assembled first, as `Module::new` did, and the prepass checks
//!   and the compiler compile the result: text is accepted, but no longer skips any check;
//! * the prepass refuses any input it cannot parse, instead of leaving it to a later stage;
//! * without `centralized_errors` (legacy), the validator of the compiler reads the module before the
//!   prepass, as in the released VM, so it refuses what cannot be parsed first, with its own
//!   error ("Validation error: ...");
//! * the compiler is called with `Module::from_binary`, and wasmer is built without `wat`;
//! * with the stack model on, a module without frame weights is refused by the prepass, however
//!   many functions it defines (import-only modules included).
//!
//! Each case is checked under every combination of `centralized_errors`, `disallow_text_format`,
//! `disallow_start_function`, `value_type_whitelist`, opcode version and stack model version.

use multiversx_chain_vm_executor::CodedError;
use multiversx_chain_vm_executor::{
    CompilationOptionsLegacy, ExecutorLegacy, InstanceConfig, InstanceLegacy, OpcodeVersion,
    StackModelVersion, VMHooksLegacyDefault,
};
use multiversx_chain_vm_executor_wasmer::WasmerExecutor;
use wat::parse_bytes as wat2wasm;

const OPTIONS: CompilationOptionsLegacy = CompilationOptionsLegacy {
    gas_limit: 1_000_000,
    opcode_trace: false,
};

const NOT_BINARY: &str = "contract code is not a binary WebAssembly module";
const MALFORMED: &str = "malformed contract code";
const VALIDATION: &str = "Validation error";
const NOT_TEXT_EITHER: &str = "Error when converting wat";
const START_REFUSED: &str = "start function is not allowed";
const REF_REFUSED: &str = "reference types in function signatures";
const TABLE_REFUSED: &str = "table must declare a maximum size";

/// A valid contract.
const PLAIN_WAT: &str = r#"(module
  (func $init (drop (i32.add (i32.const 1) (i32.const 2))))
  (memory $memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))"#;

/// A guest start function: refused when `disallow_start_function` is set.
const START_WAT: &str = r#"(module
  (func $start (i32.store8 (i32.const 0) (i32.const 42)))
  (start $start)
  (func $init)
  (memory $memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))"#;

/// No local function at all, the start function is an imported `() -> ()` VM hook: the stack
/// limit middleware never runs for such a module, only the prepass sees it.
const IMPORT_ONLY_START_WAT: &str = r#"(module
  (import "env" "checkNoPayment" (func $hook))
  (start $hook)
  (memory $memory 1)
  (export "memory" (memory 0)))"#;

/// Import-only, with a reference type in the import signature (Singlepass `todo!` panic).
const IMPORT_ONLY_REF_WAT: &str = r#"(module
  (import "env" "bigIntNew" (func (param externref)))
  (memory $memory 1)
  (export "memory" (memory 0)))"#;

/// A table without a maximum: refused always.
const TABLE_WAT: &str = r#"(module
  (table 1 funcref)
  (func $init)
  (memory $memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))"#;

const ALL_WAT: [&str; 5] = [
    PLAIN_WAT,
    START_WAT,
    IMPORT_ONLY_START_WAT,
    IMPORT_ONLY_REF_WAT,
    TABLE_WAT,
];

fn all_configs() -> Vec<InstanceConfig> {
    let mut configs = Vec::new();
    for disallow_text_format in [false, true] {
        for config in configs_with_text_flag(disallow_text_format) {
            for centralized_errors in [false, true] {
                configs.push(InstanceConfig {
                    centralized_errors,
                    ..config.clone()
                });
            }
        }
    }
    configs
}

/// The error of a binary module that cannot be parsed: the prepass's when it runs first, the
/// validator's otherwise.
fn unparsable(config: &InstanceConfig) -> &'static str {
    if config.centralized_errors {
        MALFORMED
    } else {
        VALIDATION
    }
}

fn configs_with_text_flag(disallow_text_format: bool) -> Vec<InstanceConfig> {
    let mut configs = Vec::new();
    for disallow_start_function in [false, true] {
        for value_type_whitelist in [false, true] {
            for opcode_version in [OpcodeVersion::V1_0, OpcodeVersion::V1_1] {
                for stack_model_version in
                    [StackModelVersion::Unconstrained, StackModelVersion::V1_0]
                {
                    configs.push(InstanceConfig {
                        disallow_text_format,
                        disallow_start_function,
                        value_type_whitelist,
                        opcode_version,
                        stack_model_version,
                        ..InstanceConfig::default()
                    });
                }
            }
        }
    }
    configs
}

fn executor(config: &InstanceConfig) -> WasmerExecutor {
    let mut executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
    executor.set_instance_config(config.clone()).unwrap();
    executor
}

fn instantiate(config: &InstanceConfig, bytes: &[u8]) -> Result<Box<dyn InstanceLegacy>, String> {
    executor(config)
        .new_instance(bytes, &OPTIONS)
        .map_err(|e| e.legacy_message())
}

fn compile(config: &InstanceConfig, bytes: &[u8]) -> Result<(), String> {
    instantiate(config, bytes).map(|_| ())
}

fn assert_refused_with(config: &InstanceConfig, bytes: &[u8], expected: &str) {
    match compile(config, bytes) {
        Ok(()) => panic!("accepted under {config:?}"),
        Err(err) => assert!(
            err.contains(expected),
            "{err} (len {}, under text {} start {} ref {} {:?})",
            bytes.len(),
            config.disallow_text_format,
            config.disallow_start_function,
            config.value_type_whitelist,
            config.stack_model_version,
        ),
    }
}

#[test]
fn binary_baseline_compiles() {
    // the same text, assembled, is a valid contract: what is refused below is the format
    let wasm = wat2wasm(PLAIN_WAT.as_bytes()).unwrap();
    for config in all_configs() {
        compile(&config, &wasm).unwrap_or_else(|err| panic!("{err} (under {config:?})"));
    }
}

/// The text as it is, and with leading whitespace or a comment.
fn text_variants(wat: &str) -> [String; 3] {
    [
        wat.to_string(),
        format!("\n  {wat}"),
        format!(";; c\n{wat}"),
    ]
}

#[test]
fn text_modules_are_refused_with_the_flag() {
    for config in configs_with_text_flag(true) {
        for wat in ALL_WAT {
            for text in text_variants(wat) {
                assert_refused_with(&config, text.as_bytes(), NOT_BINARY);
            }
        }
    }
}

#[test]
fn text_modules_are_assembled_then_checked_without_the_flag() {
    for config in configs_with_text_flag(false) {
        for text in text_variants(PLAIN_WAT) {
            compile(&config, text.as_bytes())
                .unwrap_or_else(|err| panic!("{err} (under {config:?})"));
        }
        for text in text_variants(START_WAT) {
            if config.disallow_start_function {
                assert_refused_with(&config, text.as_bytes(), START_REFUSED);
            } else {
                compile(&config, text.as_bytes())
                    .unwrap_or_else(|err| panic!("{err} (under {config:?})"));
            }
        }
        for text in text_variants(IMPORT_ONLY_START_WAT) {
            if config.disallow_start_function {
                assert_refused_with(&config, text.as_bytes(), START_REFUSED);
            }
        }
        for text in text_variants(IMPORT_ONLY_REF_WAT) {
            if config.value_type_whitelist {
                assert_refused_with(&config, text.as_bytes(), REF_REFUSED);
            }
        }
        for text in text_variants(TABLE_WAT) {
            // the table rule is always on: it was skipped for text before
            assert_refused_with(&config, text.as_bytes(), TABLE_REFUSED);
        }
    }
}

#[test]
fn text_modules_behave_like_their_binary_without_the_flag() {
    for config in configs_with_text_flag(false) {
        for wat in ALL_WAT {
            if wat == IMPORT_ONLY_REF_WAT && !config.value_type_whitelist {
                // Singlepass panics compiling it, binary or text (the reason for the flag)
                continue;
            }
            let binary = wat2wasm(wat.as_bytes()).unwrap();
            let expected = compile(&config, &binary);
            for text in text_variants(wat) {
                assert_eq!(
                    compile(&config, text.as_bytes()),
                    expected,
                    "{wat} (under {config:?})"
                );
            }
        }
    }
}

#[test]
fn start_function_of_a_text_module_runs_without_the_flag() {
    // what the finding is about: the start function runs during instantiation (the Go scenario
    // `test/wat-text` shows it on chain)
    let config = InstanceConfig::default();
    assert!(!config.disallow_text_format && !config.disallow_start_function);
    let instance = instantiate(&config, START_WAT.as_bytes()).unwrap();
    assert_eq!(instance.memory_load(0, 1).unwrap(), &[42]);
}

#[test]
fn invalid_text_is_refused_without_the_flag() {
    for config in configs_with_text_flag(false) {
        for bytes in [
            &b"(module"[..],
            b"not wasm",
            b"(module (func $f (i32.nope)))",
        ] {
            assert_refused_with(&config, bytes, NOT_TEXT_EITHER);
        }
    }
}

#[test]
fn import_only_start_and_ref_modules_are_refused_in_binary() {
    // the binary form of the import-only modules: refused by the prepass when the flags are on,
    // with or without the stack model (no local function for the middleware to refuse)
    let start = wat2wasm(IMPORT_ONLY_START_WAT.as_bytes()).unwrap();
    let ref_import = wat2wasm(IMPORT_ONLY_REF_WAT.as_bytes()).unwrap();
    for config in all_configs() {
        if config.disallow_start_function {
            assert_refused_with(&config, &start, START_REFUSED);
        }
        if config.value_type_whitelist {
            assert_refused_with(&config, &ref_import, REF_REFUSED);
        }
    }
}

#[test]
fn wrong_magic_or_version_is_refused() {
    let wasm = wat2wasm(PLAIN_WAT.as_bytes()).unwrap().to_vec();
    // not even the magic: refused as not binary with the flag, as invalid text without it
    // (empty code: `empty_code_is_refused`)
    let mut no_magic: Vec<Vec<u8>> = vec![b"\0as".to_vec()];
    // the magic, but not version 1: refused either way (text assembly leaves anything that
    // starts with the magic as it is)
    let mut wrong_version: Vec<Vec<u8>> = vec![b"\0asm".to_vec()];
    for (index, value) in [(0, b'x'), (1, b'A'), (4, 2), (4, 0), (5, 1), (7, 1)] {
        let mut bytes = wasm.clone();
        bytes[index] = value;
        if index < 4 {
            no_magic.push(bytes);
        } else {
            wrong_version.push(bytes);
        }
    }
    for config in all_configs() {
        // `disallow_text_format` checks the header before anything else; otherwise, without
        // `centralized_errors`, the validator reads it first
        let wrong_version_error = if config.disallow_text_format || config.centralized_errors {
            NOT_BINARY
        } else {
            VALIDATION
        };
        for bytes in &wrong_version {
            assert_refused_with(&config, bytes, wrong_version_error);
        }
        for bytes in &no_magic {
            if config.disallow_text_format {
                assert_refused_with(&config, bytes, NOT_BINARY);
            } else {
                assert!(
                    compile(&config, bytes).is_err(),
                    "{bytes:?} (under {config:?})"
                );
            }
        }
    }
}

/// The offsets at which a section ends (the header included): the only places where a
/// truncated module is still well framed. With the id of the section that ends there.
fn section_ends(wasm: &[u8]) -> Vec<(usize, u8)> {
    let mut ends = vec![(8, 0)];
    let mut pos = 8;
    while pos < wasm.len() {
        let id = wasm[pos];
        pos += 1;
        let (mut size, mut shift) = (0usize, 0);
        loop {
            let byte = wasm[pos];
            pos += 1;
            size |= ((byte & 0x7f) as usize) << shift;
            shift += 7;
            if byte & 0x80 == 0 {
                break;
            }
        }
        pos += size;
        ends.push((pos, id));
    }
    ends
}

#[test]
fn every_truncation_is_refused() {
    let wasm = wat2wasm(START_WAT.as_bytes()).unwrap().to_vec();
    let ends = section_ends(&wasm);
    assert_eq!(ends.last().unwrap().0, wasm.len());
    // past the last non-custom section only custom sections (the names) are cut: still the
    // whole contract
    let complete = ends.iter().rev().find(|(_, id)| *id != 0).unwrap().0;
    for config in all_configs() {
        for len in 8..wasm.len() {
            let prefix = &wasm[..len];
            if ends.iter().any(|(end, _)| *end == len) {
                if len < complete {
                    // cut at a section boundary: a smaller, well-framed module, refused later
                    // for what it lacks (code for its functions, a memory, ...)
                    assert!(compile(&config, prefix).is_err(), "len {len}");
                }
            } else {
                // cut inside a section: must not get past the prepass (which may first refuse
                // the start section, before the cut)
                let err = compile(&config, prefix).expect_err("truncated module accepted");
                let start_refused = config.disallow_start_function && err.contains(START_REFUSED);
                assert!(
                    err.contains(unparsable(&config)) || start_refused,
                    "len {len}: {err}"
                );
            }
        }
    }
}

#[test]
fn garbage_after_the_header_is_refused() {
    let mut cases: Vec<Vec<u8>> = vec![
        // unknown section id
        b"\0asm\x01\0\0\0\x7f\x00".to_vec(),
        // section longer than the module
        b"\0asm\x01\0\0\0\x01\x7f\x00".to_vec(),
        // bad LEB128
        b"\0asm\x01\0\0\0\x01\xff\xff\xff\xff\xff\x00".to_vec(),
        // invalid type form
        b"\0asm\x01\0\0\0\x01\x02\x01\xff".to_vec(),
        // module-linking section (id 14)
        b"\0asm\x01\0\0\0\x0e\x01\x00".to_vec(),
    ];
    // trailing garbage after a valid module
    let mut trailing = wat2wasm(PLAIN_WAT.as_bytes()).unwrap().to_vec();
    trailing.extend_from_slice(b"(module)");
    cases.push(trailing);
    for config in all_configs() {
        for bytes in &cases {
            assert_refused_with(&config, bytes, unparsable(&config));
        }
    }
}

/// Without `centralized_errors`, a module that the validator refuses gets the validator's error, as in
/// the released VM, even when the prepass would refuse it first (here: an operator that is not on
/// the whitelist, before the invalid function).
#[test]
fn without_centralized_errors_the_validator_error_comes_first() {
    let unknown_section = b"\0asm\x01\0\0\0\x20\0".to_vec();
    let float_then_invalid = wat2wasm(
        br#"(module
  (memory 1)
  (export "memory" (memory 0))
  (func (export "init") (drop (f32.const 1)))
  (func (drop (i64.add (i32.const 1) (i32.const 2)))))"#,
    )
    .unwrap();
    let released = InstanceConfig::default();
    assert_eq!(
        compile(&released, &unknown_section).unwrap_err(),
        "Validation error: invalid section code: 32 (at offset 10)"
    );
    assert!(
        compile(&released, &float_then_invalid)
            .unwrap_err()
            .starts_with("Validation error: type mismatch"),
    );

    let hardened = InstanceConfig {
        centralized_errors: true,
        ..InstanceConfig::default()
    };
    assert_eq!(
        compile(&hardened, &unknown_section).unwrap_err(),
        "malformed contract code: unknown section id 32"
    );
    assert!(
        compile(&hardened, &float_then_invalid)
            .unwrap_err()
            .contains("Unsupported operator: F32Const"),
    );
}

/// Empty code is refused before any other check with `centralized_errors`. Without it, the host
/// refuses empty code before calling the executor, which only checks that it is refused.
#[test]
fn empty_code_is_refused() {
    for config in all_configs() {
        let err = compile(&config, &[]).unwrap_err();
        if config.centralized_errors {
            assert_eq!(err, "contract code is empty");
        }
    }
}
