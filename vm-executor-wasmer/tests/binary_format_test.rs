//! The format of the contract code, and a prepass that fails closed.
//!
//! Advisory finding: `prepass_module` stopped at bytes it could not parse and returned `Ok`, and
//! `Module::new` (with wasmer's `wat` feature on) assembled WebAssembly text. A contract deployed
//! as text therefore skipped every prepass check (start function, reference types, tables) and
//! was compiled anyway. Now:
//!
//! * anything that does not start with the binary magic and version 1 is refused, text included;
//! * the prepass refuses any input it cannot parse, instead of leaving it to a later stage;
//! * the compiler is called with `Module::from_binary`, and wasmer is built without `wat`;
//! * with the stack model on, a module without frame weights is refused by the prepass, however
//!   many functions it defines (import-only modules included).
//!
//! Each case is checked under every combination of opcode version and stack model version.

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

const NOT_BINARY: &str = "not a wasm binary";
const MALFORMED: &str = "malformed code";
const START_REFUSED: &str = "start function not allowed";
const REF_REFUSED: &str = "value type not allowed (reference)";

/// A valid contract.
const PLAIN_WAT: &str = r#"(module
  (func $init (drop (i32.add (i32.const 1) (i32.const 2))))
  (memory $memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))"#;

/// A guest start function: always refused.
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
    for opcode_version in [OpcodeVersion::V1_0, OpcodeVersion::V1_1] {
        for stack_model_version in [StackModelVersion::Unconstrained, StackModelVersion::V1_0] {
            configs.push(InstanceConfig {
                opcode_version,
                stack_model_version,
                ..InstanceConfig::default()
            });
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
        .map_err(|e| e.to_string())
}

fn compile(config: &InstanceConfig, bytes: &[u8]) -> Result<(), String> {
    instantiate(config, bytes).map(|_| ())
}

fn assert_refused_with(config: &InstanceConfig, bytes: &[u8], expected: &str) {
    match compile(config, bytes) {
        Ok(()) => panic!("accepted under {config:?}"),
        Err(err) => assert!(
            err.contains(expected),
            "{err} (len {}, under {config:?})",
            bytes.len(),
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
fn text_modules_are_refused() {
    for config in all_configs() {
        for wat in ALL_WAT {
            for text in text_variants(wat) {
                assert_refused_with(&config, text.as_bytes(), NOT_BINARY);
            }
        }
    }
}

#[test]
fn import_only_start_and_ref_modules_are_refused_in_binary() {
    // the binary form of the import-only modules: refused by the prepass, with or without the
    // stack model (no local function for the middleware to refuse)
    let start = wat2wasm(IMPORT_ONLY_START_WAT.as_bytes()).unwrap();
    let ref_import = wat2wasm(IMPORT_ONLY_REF_WAT.as_bytes()).unwrap();
    for config in all_configs() {
        assert_refused_with(&config, &start, START_REFUSED);
        assert_refused_with(&config, &ref_import, REF_REFUSED);
    }
}

#[test]
fn wrong_magic_or_version_is_refused() {
    let wasm = wat2wasm(PLAIN_WAT.as_bytes()).unwrap().to_vec();
    // not even the magic (empty code: `empty_code_is_refused`)
    let mut no_magic: Vec<Vec<u8>> = vec![b"\0as".to_vec()];
    // the magic, but not version 1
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
    // the header is checked before anything else reads the bytes
    for config in all_configs() {
        for bytes in wrong_version.iter().chain(&no_magic) {
            assert_refused_with(&config, bytes, NOT_BINARY);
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
                let start_refused = err.contains(START_REFUSED);
                assert!(err.contains(MALFORMED) || start_refused, "len {len}: {err}");
            }
        }
    }
}

#[test]
fn garbage_after_the_header_is_refused() {
    let mut cases: Vec<(Vec<u8>, &str)> = vec![
        // unknown section id
        (b"\0asm\x01\0\0\0\x7f\x00".to_vec(), "unknown section"),
        // section longer than the module
        (b"\0asm\x01\0\0\0\x01\x7f\x00".to_vec(), MALFORMED),
        // bad LEB128
        (
            b"\0asm\x01\0\0\0\x01\xff\xff\xff\xff\xff\x00".to_vec(),
            MALFORMED,
        ),
        // invalid type form
        (b"\0asm\x01\0\0\0\x01\x02\x01\xff".to_vec(), MALFORMED),
        // module-linking section (id 14)
        (
            b"\0asm\x01\0\0\0\x0e\x01\x00".to_vec(),
            "module linking not allowed",
        ),
    ];
    // trailing garbage after a valid module
    let mut trailing = wat2wasm(PLAIN_WAT.as_bytes()).unwrap().to_vec();
    trailing.extend_from_slice(b"(module)");
    cases.push((trailing, MALFORMED));
    for config in all_configs() {
        for (bytes, expected) in &cases {
            assert_refused_with(&config, bytes, expected);
        }
    }
}

/// The prepass runs before the validator of the compiler: a module that both refuse gets the error
/// of the prepass (here: bytes it cannot parse, and an operator that is not on the whitelist,
/// before an invalid function).
#[test]
fn the_prepass_error_comes_first() {
    let unknown_section = b"\0asm\x01\0\0\0\x20\0".to_vec();
    let float_then_invalid = wat2wasm(
        br#"(module
  (memory 1)
  (export "memory" (memory 0))
  (func (export "init") (drop (f32.const 1)))
  (func (drop (i64.add (i32.const 1) (i32.const 2)))))"#,
    )
    .unwrap();
    let config = InstanceConfig::default();
    assert_eq!(
        compile(&config, &unknown_section).unwrap_err(),
        "could not create wasmer instance: unknown section: id 32"
    );
    assert!(
        compile(&config, &float_then_invalid)
            .unwrap_err()
            .contains("opcode not allowed: F32Const"),
    );
}

/// Empty code is refused before any other check.
#[test]
fn empty_code_is_refused() {
    for config in all_configs() {
        assert_eq!(
            compile(&config, &[]).unwrap_err(),
            "could not create wasmer instance: empty code"
        );
    }
}
