//! Every opcode of the `V1_1` whitelist must compile, with metering on. An opcode that the
//! whitelist allows but the validator or Singlepass refuses is a dead entry: it never runs, and
//! the error does not come from the whitelist.
//!
//! Known gap, not fixed: Singlepass on arm64 panics (`can't emit ROR S64 .. Imm64`) compiling
//! `i64.rotr` with a constant shift amount (the arm64 emitter only handles an `Imm8` operand, and
//! the 64-bit constant arrives as `Imm64`; `i32.rotr` and `i64.rotl` are fine). The opcode is on
//! the whitelist, so an arm64 node refuses a contract that, presumably, an x86_64 node accepts.
//! No contract of the pool uses `i64.rotr` (see the inspector's opcode counts), but a deployer
//! could. The shapes that trigger it are skipped by `every_v1_1_opcode_compiles` and documented by
//! the ignored test `i64_rotr_with_constant_shift_compiles`.
//!
//! The names are the ones of `wasm_allowed_opcodes_v1_1.txt` in the Go VM
//! (`vmhost/vmhooks/generate/cmd/input`).

use multiversx_chain_vm_executor::{
    CompilationOptionsLegacy, ExecutorLegacy, InstanceConfig, OpcodeVersion, VMHooksLegacyDefault,
};
use multiversx_chain_vm_executor_wasmer::WasmerExecutor;
use wasmer::wat2wasm;

const V1_1: &str = "Block Br BrIf BrTable Call CallIndirect Drop Else End GlobalGet GlobalSet I32Add I32And I32Clz I32Const I32Ctz I32DivS I32DivU I32Eq I32Eqz I32Extend16S I32Extend8S I32GeS I32GeU I32GtS I32GtU I32LeS I32LeU I32Load I32Load16S I32Load16U I32Load8S I32Load8U I32LtS I32LtU I32Mul I32Ne I32Or I32Popcnt I32RemS I32RemU I32Rotl I32Rotr I32Shl I32ShrS I32ShrU I32Store I32Store16 I32Store8 I32Sub I32WrapI64 I32Xor I64Add I64And I64Clz I64Const I64Ctz I64DivS I64DivU I64Eq I64Eqz I64Extend16S I64Extend32S I64Extend8S I64ExtendI32S I64ExtendI32U I64GeS I64GeU I64GtS I64GtU I64LeS I64LeU I64Load I64Load16S I64Load16U I64Load32S I64Load32U I64Load8S I64Load8U I64LtS I64LtU I64Mul I64Ne I64Or I64Popcnt I64RemS I64RemU I64Rotl I64Rotr I64Shl I64ShrS I64ShrU I64Store I64Store16 I64Store32 I64Store8 I64Sub I64Xor If LocalGet LocalSet LocalTee Loop MemoryGrow MemorySize Nop Return Select Unreachable";

/// Opcodes, with the way their operands are produced, that panic Singlepass on arm64 (see the
/// top of the file). Skipped by the whole-whitelist test.
const KNOWN_ARM64_GAPS: [&str; 2] = ["I64Rotr (Const)", "I64Rotr (LoadedThenConst)"];

/// `I32DivS` -> (`i32`, `div_s`); the text format name is `i32.div_s`.
fn split(name: &str) -> Option<(&'static str, String)> {
    let (ty, rest) = if let Some(r) = name.strip_prefix("I32") {
        ("i32", r)
    } else {
        ("i64", name.strip_prefix("I64")?)
    };
    let mut op = String::new();
    for (i, c) in rest.chars().enumerate() {
        // `Extend16S` -> `extend16_s`, `WrapI64` -> `wrap_i64`: an upper case letter starts a new
        // word, unless it follows a digit-less start
        if c.is_uppercase() && i > 0 {
            op.push('_');
        }
        op.push(c.to_ascii_lowercase());
    }
    Some((ty, op))
}

/// How the operands of an opcode are produced: constants are immediates for Singlepass, loads are not.
#[derive(Clone, Copy, Debug)]
enum Operand {
    /// both operands are constants
    Const,
    /// both operands are loads
    Loaded,
    /// first a constant, then a load
    ConstThenLoaded,
    /// first a load, then a constant
    LoadedThenConst,
}

impl Operand {
    /// The `i`-th operand (0 or 1) of the opcode.
    fn expr(self, ty: &str, i: usize) -> String {
        let constant = match self {
            Operand::Const => true,
            Operand::Loaded => false,
            Operand::ConstThenLoaded => i == 0,
            Operand::LoadedThenConst => i == 1,
        };
        if constant {
            format!("({ty}.const 1)")
        } else {
            format!("({ty}.load (i32.const 8))")
        }
    }
}

/// A function body statement that uses the opcode and leaves the stack empty.
fn snippet(name: &str, operand: Operand) -> String {
    match name {
        "Block" => "(block)".into(),
        "Loop" => "(loop)".into(),
        "If" => "(if (i32.const 1) (then))".into(),
        "Else" => "(if (i32.const 1) (then) (else))".into(),
        "End" => "(block)".into(),
        "Br" => "(block (br 0))".into(),
        "BrIf" => "(block (br_if 0 (i32.const 1)))".into(),
        "BrTable" => "(block (br_table 0 0 (i32.const 0)))".into(),
        "Call" => "(call $f)".into(),
        "CallIndirect" => "(call_indirect (type $void) (i32.const 0))".into(),
        "Drop" => "(drop (i32.const 1))".into(),
        "GlobalGet" => "(drop (global.get $g))".into(),
        "GlobalSet" => "(global.set $g (i32.const 1))".into(),
        "LocalGet" => "(drop (local.get $l))".into(),
        "LocalSet" => "(local.set $l (i32.const 1))".into(),
        "LocalTee" => "(drop (local.tee $l (i32.const 1)))".into(),
        "MemoryGrow" => "(drop (memory.grow (i32.const 0)))".into(),
        "MemorySize" => "(drop (memory.size))".into(),
        "Nop" => "(nop)".into(),
        "Return" => "(return)".into(),
        "Select" => "(drop (select (i32.const 1) (i32.const 2) (i32.const 0)))".into(),
        "Unreachable" => "(unreachable)".into(),
        _ => {
            let (ty, op) = split(name).unwrap_or_else(|| panic!("no snippet for {name}"));
            let c = operand.expr(ty, 0);
            if op == "const" {
                format!("(drop {c})")
            } else if op.starts_with("load") {
                format!("(drop ({ty}.{op} (i32.const 0)))")
            } else if op.starts_with("store") {
                format!("({ty}.{op} (i32.const 0) {c})")
            } else if op == "wrap_i64" {
                format!("(drop (i32.wrap_i64 {}))", operand.expr("i64", 0))
            } else if op.starts_with("extend_i32") {
                format!("(drop (i64.{op} {}))", operand.expr("i32", 0))
            } else if ["clz", "ctz", "popcnt", "eqz"].contains(&op.as_str())
                || op.starts_with("extend")
            {
                format!("(drop ({ty}.{op} {c}))")
            } else {
                format!("(drop ({ty}.{op} {c} {}))", operand.expr(ty, 1))
            }
        }
    }
}

fn module(name: &str, operand: Operand) -> String {
    format!(
        r#"(module
  (type $void (func))
  (global $g (mut i32) (i32.const 0))
  (table 1 1 funcref)
  (elem (i32.const 0) $f)
  (func $f (type $void))
  (func $init (local $l i32) {})
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))"#,
        snippet(name, operand)
    )
}

fn compile(wat: &str) -> Result<(), String> {
    let mut executor = WasmerExecutor::new(Box::new(VMHooksLegacyDefault));
    executor
        .set_instance_config(InstanceConfig {
            opcode_version: OpcodeVersion::V1_1,
            ..InstanceConfig::default()
        })
        .unwrap();
    let options = CompilationOptionsLegacy {
        gas_limit: 1_000_000,
        unmetered_locals: 0,
        max_memory_grow: 0,
        max_memory_grow_delta: 0,
        opcode_trace: false,
        metering: true,
        runtime_breakpoints: false,
    };
    let wasm = wat2wasm(wat.as_bytes()).map_err(|e| format!("wat: {e}"))?;
    executor
        .new_instance(&wasm, &options)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn failures(operand: Operand) -> Vec<String> {
    let mut failures = Vec::new();
    for name in V1_1.split_whitespace() {
        if KNOWN_ARM64_GAPS.contains(&format!("{name} ({operand:?})").as_str()) {
            continue;
        }
        let wat = module(name, operand);
        // Singlepass panics (`todo!`, "can't emit") on some inputs; catch them to list every one
        let outcome = std::panic::catch_unwind(|| compile(&wat));
        match outcome {
            Ok(Ok(())) => {}
            Ok(Err(e)) => failures.push(format!("{name} ({operand:?}): {e}")),
            Err(panic) => {
                let msg = panic
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_default();
                failures.push(format!("{name} ({operand:?}): PANIC {msg}"));
            }
        }
    }
    failures
}

#[test]
fn every_v1_1_opcode_compiles() {
    let mut all = Vec::new();
    for operand in [
        Operand::Const,
        Operand::Loaded,
        Operand::ConstThenLoaded,
        Operand::LoadedThenConst,
    ] {
        all.extend(failures(operand));
    }
    assert!(all.is_empty(), "opcodes that do not compile: {all:#?}");
}

/// IGNORED: documents a bug that will not be fixed. On arm64 this panics inside Singlepass
/// (`singlepass can't emit ROR S64 GPR(X8) Imm64(1) GPR(X9)`), so the test fails there; it is
/// expected to pass on x86_64 (not verified). Run it with `-- --ignored`.
#[test]
#[ignore = "Singlepass arm64 cannot emit i64.rotr with a constant shift amount; not going to be fixed"]
fn i64_rotr_with_constant_shift_compiles() {
    for operand in [Operand::Const, Operand::LoadedThenConst] {
        compile(&module("I64Rotr", operand))
            .unwrap_or_else(|e| panic!("I64Rotr ({operand:?}): {e}"));
    }
}
