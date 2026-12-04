//! The native stack that one synchronous contract call puts on top of the calling function: the
//! nested contract (its compilation, its instance, its execution) runs on the same thread stack,
//! below the host function. The stack model has no weight for it, because the nested instance has a
//! counter of its own; this test checks the assumption behind that choice: what a call adds is a
//! small part of the budget of one instance (`max_weight`), so 10 nested levels stay a small part of
//! 10 budgets.
//!
//! Two measurements, none of which overflows:
//! * the stack that each level of nested calls adds (a deeper nesting minus a shallower one);
//! * the peak of compiling a module in the host function (painted stack), for modules of a few
//!   shapes, the largest that the function limits of the model admit (control depth, locals, open
//!   block state). `FUZZ_WASM=<path>[,<path>...]` adds real contracts.
//!
//! `cargo test --release --test host_call_weight -- --nocapture`

use multiversx_chain_vm_executor::{StackModel, StackModelVersion};
use stack_weight_fuzz::engine::{Engine, bytes_per_nested_call};
use stack_weight_fuzz::engine_wasmer2::Wasmer2;

fn modules() -> Vec<(String, Vec<u8>)> {
    let limits = StackModel::of_version(StackModelVersion::V1_0)
        .unwrap()
        .limits;
    let depth = limits.max_control_depth as usize;
    let locals = 3990;
    // nested blocks that each hold all the locals, as many as the open block state allows
    let state_depth = limits.max_open_block_state as usize / locals;
    let wat = |name: &str, text: String| {
        (
            name.to_owned(),
            wat::parse_str(text).expect("wat of the test"),
        )
    };
    let prelude = "(memory 1) (export \"memory\" (memory 0)) (func (export \"init\"))";
    let mut modules = vec![
        wat("empty contract", format!("(module {prelude})")),
        wat(
            &format!("{depth} nested blocks"),
            format!(
                "(module {prelude} (func {}nop{}))",
                "(block ".repeat(depth),
                ")".repeat(depth)
            ),
        ),
        wat(
            "4000 locals, long body",
            format!(
                "(module {prelude} (func (param i64 i64) (local {}) {}))",
                "i64 ".repeat(locals),
                "local.get 0 local.get 1 i64.add drop ".repeat(20000)
            ),
        ),
        // a module of one function is compiled on the calling thread (more functions are compiled
        // by the worker threads of the compiler), so these are the worst cases for the host stack
        wat(
            &format!("one function, {depth} nested blocks"),
            format!(
                "(module (memory 1) (export \"memory\" (memory 0)) (func (export \"init\") {}nop{}))",
                "(block ".repeat(depth),
                ")".repeat(depth)
            ),
        ),
        wat(
            &format!("one function, {locals} locals, {state_depth} nested blocks"),
            format!(
                "(module (memory 1) (export \"memory\" (memory 0)) (func (export \"init\") (local {}) {}{}{}))",
                "i64 ".repeat(locals),
                "(block ".repeat(state_depth),
                "local.get 0 local.get 1 i64.add drop ".repeat(20000),
                ")".repeat(state_depth)
            ),
        ),
        wat(
            "one function, 4000 locals, long body",
            format!(
                "(module (memory 1) (export \"memory\" (memory 0)) (func (export \"init\") (local {}) {}))",
                "i64 ".repeat(locals),
                "local.get 0 local.get 1 i64.add drop ".repeat(20000)
            ),
        ),
        wat(
            "2000 small functions",
            format!(
                "(module {prelude} {})",
                "(func (param i32) local.get 0 drop) ".repeat(2000)
            ),
        ),
    ];
    for path in std::env::var("FUZZ_WASM").unwrap_or_default().split(',') {
        if !path.is_empty() {
            modules.push((
                path.to_owned(),
                std::fs::read(path).expect("FUZZ_WASM file"),
            ));
        }
    }
    modules
}

fn measure(stack_model: bool) {
    let engine = Wasmer2 { stack_model };
    println!("[{}]", engine.name());
    let hop = bytes_per_nested_call(&engine, 2, 12).unwrap();
    println!("  one nested call (tiny nested contract): {hop:.0} bytes");
    // the first compilation of the process runs one-time initializations on the stack (the host
    // does it at the first contract of the node, at the outermost level, never inside a nested call)
    let modules = modules();
    let cold = engine.compile_stack_peak(&modules[0].1).unwrap();
    println!("  first compilation of the process: peak {cold} bytes (not counted)");
    let mut worst = 0usize;
    for (name, wasm) in modules {
        let peak = engine.compile_stack_peak(&wasm).unwrap();
        println!(
            "  compiling {name} ({} bytes): peak {peak} bytes",
            wasm.len()
        );
        worst = worst.max(peak);
    }
    let need = hop as usize + worst;
    let budget = StackModel::of_version(StackModelVersion::V1_0)
        .unwrap()
        .max_weight as usize;
    println!("  nested call + worst compilation: {need} bytes; budget of one instance {budget}");
    // 10 nested levels add 10 * need above 10 budgets: at most 10% of them, whatever the Go side adds
    assert!(
        need * 10 <= budget,
        "a nested call uses {need} bytes, over 10% of the budget {budget}"
    );
}

#[test]
#[cfg_attr(
    not(optimized),
    ignore = "measures the optimized code: run with --release"
)]
fn a_nested_call_is_a_small_part_of_the_budget() {
    measure(false);
}

#[test]
#[cfg_attr(
    not(optimized),
    ignore = "measures the optimized code: run with --release"
)]
fn a_nested_call_is_a_small_part_of_the_budget_with_the_stack_limits_on() {
    measure(true);
}
