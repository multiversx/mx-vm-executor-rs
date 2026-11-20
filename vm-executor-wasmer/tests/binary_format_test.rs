//! Only binary modules reach the compiler, and the prepass fails closed.
//!
//! Advisory finding: `prepass_module` stopped at bytes it could not parse and returned `Ok`, and
//! `Module::new` (with wasmer's `wat` feature on) assembled WebAssembly text. A contract deployed
//! as text therefore skipped every prepass check (start function, reference types, tables) and
//! was compiled anyway. Now:
//!
//! * the prepass refuses anything that does not start with the binary magic and version 1;
//! * it refuses any input it cannot parse, instead of leaving it to a later stage;
//! * the compiler is called with `Module::from_binary` and wasmer is built without `wat`;
//! * with the stack model on, a module without frame weights is refused by the prepass, however
//!   many functions it defines (import-only modules included).
//!
//! Each case is checked under every combination of `disallow_start_function`,
//! `disallow_ref_params`, opcode version and stack model version.

use multiversx_chain_vm_executor::{
    CompilationOptionsLegacy, ExecutorLegacy, InstanceConfig, OpcodeVersion, StackModelVersion,
    VMHooksLegacyDefault,
};
use multiversx_chain_vm_executor_wasmer::WasmerExecutor;
use wat::parse_bytes as wat2wasm;

const OPTIONS: CompilationOptionsLegacy = CompilationOptionsLegacy {
    gas_limit: 1_000_000,
    opcode_trace: false,
};

const NOT_BINARY: &str = "contract code is not a binary WebAssembly module";
const MALFORMED: &str = "malformed contract code";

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
    for disallow_start_function in [false, true] {
        for disallow_ref_params in [false, true] {
            for opcode_version in [OpcodeVersion::V1_0, OpcodeVersion::V1_1] {
                for stack_model_version in
                    [StackModelVersion::Unconstrained, StackModelVersion::V1_0]
                {
                    configs.push(InstanceConfig {
                        disallow_start_function,
                        disallow_ref_params,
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

fn compile(config: &InstanceConfig, bytes: &[u8]) -> Result<(), String> {
    executor(config)
        .new_instance(bytes, &OPTIONS)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn assert_refused_with(config: &InstanceConfig, bytes: &[u8], expected: &str) {
    match compile(config, bytes) {
        Ok(()) => panic!("accepted under {config:?}"),
        Err(err) => assert!(
            err.contains(expected),
            "{err} (len {}, under {:?} {:?})",
            bytes.len(),
            config.stack_model_version,
            config.disallow_start_function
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

#[test]
fn text_modules_are_refused_under_every_config() {
    for config in all_configs() {
        for wat in ALL_WAT {
            assert_refused_with(&config, wat.as_bytes(), NOT_BINARY);
            // leading whitespace or a comment do not change anything
            assert_refused_with(&config, format!("\n  {wat}").as_bytes(), NOT_BINARY);
            assert_refused_with(&config, format!(";; c\n{wat}").as_bytes(), NOT_BINARY);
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
            assert_refused_with(&config, &start, "start function is not allowed");
        }
        if config.disallow_ref_params {
            assert_refused_with(
                &config,
                &ref_import,
                "reference types in function signatures",
            );
        }
    }
}

#[test]
fn wrong_magic_or_version_is_refused() {
    let wasm = wat2wasm(PLAIN_WAT.as_bytes()).unwrap().to_vec();
    let mut cases: Vec<Vec<u8>> = vec![vec![], b"\0as".to_vec(), b"\0asm".to_vec()];
    for (index, value) in [(0, b'x'), (1, b'A'), (4, 2), (4, 0), (5, 1), (7, 1)] {
        let mut bytes = wasm.clone();
        bytes[index] = value;
        cases.push(bytes);
    }
    for config in all_configs() {
        for bytes in &cases {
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
                let start_refused =
                    config.disallow_start_function && err.contains("start function is not allowed");
                assert!(err.contains(MALFORMED) || start_refused, "len {len}: {err}");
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
            assert_refused_with(&config, bytes, MALFORMED);
        }
    }
}
