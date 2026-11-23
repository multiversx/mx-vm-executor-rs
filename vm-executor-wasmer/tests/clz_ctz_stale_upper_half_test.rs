//! Singlepass x86_64: `i32.clz` / `i32.ctz` of a zero whose register holds stale upper 32 bits.
//!
//! The emitters (`machine_x64.rs`, `i32_clz` / `i32_ctz`, when the CPU path without `lzcnt` / `tzcnt`
//! is taken, which is always the case on x86_64 in this fork) test a register operand for zero with
//! a 64-bit `test`, then run a 32-bit `bsr` / `bsf`. Both are wrong when the upper 32 bits of the
//! register are not zero: the zero test does not take the `zero_path`, and `bsr` / `bsf` run on a
//! zero source (undefined; the result is not 32).
//!
//! How the stale upper half is made, with the production executor and all its middlewares:
//!
//! 1. `fill` keeps 9 `i64` operands live. Singlepass has 6 registers for the value stack (RSI, RDI,
//!    R8-R11), the other values go to 8-byte slots in the frame, and `fill` writes `-1` (all bits
//!    set) to them: the native stack now holds ones where the slots are.
//! 2. `probe` has the same frame shape and is called from the same place, so its value-stack slots
//!    are the same bytes. It keeps 6 `i32` loads live (all 6 registers), then makes an `i32` zero
//!    with `i32.const 5, i32.const 5, i32.sub`: the result goes to the 7th value, a slot, with a
//!    4-byte store, so the upper 4 bytes keep the ones of `fill`. `local.set` copies the slot with a
//!    64-bit move into a local register (stale upper half included); after dropping the 6 values,
//!    `local.get` copies it into a free value register, and `clz` / `ctz` tests that register.
//!
//! Expected (wasm semantics): `clz(0) == ctz(0) == 32`. Fails on x86_64 while the fork has the bug.
//! The executor is not at fault, the test lives here because this is the production path (opcode
//! whitelist, metering, stack model), and it must keep passing after the fork is fixed.
//!
//! Ignored for now: the fix is in a private wasmer fork (see `scripts/wasmer-fork-patch.sh`), CI builds the public
//! pinned rev, which still has the bug. Re-enable (remove the `#[ignore]`s) when the fork fix is public and pinned.
//! Run it locally with the patched fork: `cargo test --target x86_64-apple-darwin --test clz_ctz_stale_upper_half_test -- --ignored`.
//!
//! On arm64 the Singlepass emitters differ and the test passes. On an Apple Silicon machine run the
//! x86_64 build under Rosetta: `cargo test --target x86_64-apple-darwin --test clz_ctz_stale_upper_half_test`
//! (needs `rustup target add x86_64-apple-darwin`). Reproduced that way on the fork rev pinned in
//! `Cargo.toml` (294849966131): `clz` returns 31 and `ctz` returns 0.

mod common;

use common::test_instance_with_options;
use multiversx_chain_vm_executor::{CompilationOptionsLegacy, InstanceConfig, InstanceLegacy};

const OPTIONS: CompilationOptionsLegacy = CompilationOptionsLegacy {
    gas_limit: 10_000_000,
    opcode_trace: false,
};

/// `i64` all ones at 8, `i32` 1 at 16.
const DATA: &str = r#"(data (i32.const 8) "\ff\ff\ff\ff\ff\ff\ff\ff\01\00\00\00")"#;

/// `fill`: 9 live `i64` operands (3 of them in slots), all ones.
fn fill() -> String {
    let loads = "(i64.load (i32.const 8))\n    ".repeat(9);
    let adds = "i64.add\n    ".repeat(8);
    format!(
        r#"(func $fill (local i64 i64)
    {loads}{adds}drop)"#
    )
}

/// `probe`: the zero in the 7th value, then `<op>` of it through a local.
/// `live` is the number of `i32` loads kept live in the registers.
fn probe(op: &str, live: usize) -> String {
    let loads = "(i32.load (i32.const 16))\n    ".repeat(live);
    let drops = "drop\n    ".repeat(live);
    format!(
        r#"(func $probe (result i32) (local i32 i32)
    {loads}i32.const 5
    i32.const 5
    i32.sub
    local.set 0
    {drops}local.get 0
    i32.{op})"#
    )
}

fn contract(op: &str, live: usize) -> String {
    format!(
        r#"(module
  (memory $memory 1)
  (export "memory" (memory 0))
  {DATA}
  {fill}
  {probe}
  (func $run (i32.store (i32.const 0) (i32.const 77)) (call $fill) (i32.store (i32.const 0) (call $probe)))
  (export "run" (func $run)))"#,
        fill = fill(),
        probe = probe(op, live),
    )
}

fn run(op: &str, live: usize) -> u32 {
    let instance: Box<dyn InstanceLegacy> =
        test_instance_with_options(&contract(op, live), &OPTIONS, InstanceConfig::default());
    instance.set_points_used(0).unwrap();
    instance.call("run").unwrap();
    let bytes = instance.memory_load(0, 4).unwrap();
    u32::from_le_bytes(bytes.try_into().unwrap())
}

/// With 6 live operands the zero is in a slot, copied through a local into a register.
#[ignore = "needs the wasmer fork fix, not in the pinned public rev yet"]
#[test]
fn clz_of_zero_with_stale_upper_half_is_32() {
    assert_eq!(run("clz", 6), 32);
}

#[ignore = "needs the wasmer fork fix, not in the pinned public rev yet"]
#[test]
fn ctz_of_zero_with_stale_upper_half_is_32() {
    assert_eq!(run("ctz", 6), 32);
}

/// Control: with fewer live operands the zero stays in a register, never in a slot, so there is no
/// stale upper half. This passes with or without the bug, and shows the setup is what matters.
#[test]
fn clz_and_ctz_of_zero_without_spill_are_32() {
    assert_eq!(run("clz", 3), 32);
    assert_eq!(run("ctz", 3), 32);
}
