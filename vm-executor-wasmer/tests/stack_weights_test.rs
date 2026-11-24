//! Two guards on the frame weights, which are a consensus rule:
//!
//! * the **golden** test: the weights of a fixed set of modules (stack model V1_0) are committed in
//!   `tests/golden/stack_weights_v1_0.txt`, so any change to the calculator, the stack effects or
//!   the constants shows up as a diff. A deliberate change of a released model is a new version, not
//!   an update of this file. Rewrite it with `UPDATE_GOLDEN=1 cargo test --test stack_weights_test golden`.
//! * the **oracle** test: the operand-stack heights of the calculator are compared with those of
//!   the validator of a recent wasmparser (`FuncValidator::operand_stack_height`), which does not
//!   depend on our tables. The calculator ignores unreachable code, the validator does not, so the
//!   calculator may be lower, never higher; and equal for code without unreachable parts. Over the
//!   code pool: `ORACLE_WASM_DIR=<dir with .wasm files> cargo test --release --test stack_weights_test
//!   oracle_over_a_directory -- --ignored --nocapture` (`ORACLE_LIMIT` caps the number of files).

use multiversx_chain_vm_executor::{FunctionLimits, StackModel, StackModelVersion};
use multiversx_chain_vm_executor_wasmer::{frame_weights, frame_weights_with_model};
use wasmparser_oracle as oracle;

/// `(name, wat, exact)`: `exact` when the code has no unreachable part, so the validator and the
/// calculator must agree on the heights.
const MODULES: &[(&str, &str, bool)] = &[
    ("empty", "(module (func))", true),
    (
        "params and locals",
        "(module (func (param i32 i64 i32) (local i32 i64 f32 f64 i32)))",
        true,
    ),
    (
        "binary operators",
        "(module (func (param i64) local.get 0 local.get 0 i64.add local.get 0 i64.mul drop))",
        true,
    ),
    (
        "deep operand stack",
        "(module (func i32.const 1 i32.const 2 i32.const 3 i32.const 4 i32.const 5 i32.const 6 \
         i32.const 7 i32.const 8 drop drop drop drop drop drop drop drop))",
        true,
    ),
    (
        "result stays on the stack",
        "(module (func (result i64) i64.const 1 i64.const 2 i64.add))",
        true,
    ),
    (
        "block with a result",
        "(module (func i32.const 1 (block (result i32) i32.const 2 i32.const 3 i32.add) drop drop))",
        true,
    ),
    (
        "if else",
        "(module (func (param i32) i32.const 9 local.get 0 \
         (if (result i32) (then i32.const 1 i32.const 2 i32.add) (else i32.const 3)) drop drop))",
        true,
    ),
    (
        "loop with a counter",
        "(module (func (local i32) (loop local.get 0 i32.const 1 i32.add local.tee 0 \
         i32.const 10 i32.lt_u br_if 0)))",
        true,
    ),
    (
        "nested blocks",
        "(module (func (block (block (block i32.const 1 i32.const 2 drop drop) i32.const 3 drop))))",
        true,
    ),
    (
        "multi-value block",
        "(module (type $t (func (param i32 i32) (result i32))) \
         (func i32.const 1 i32.const 2 i32.const 3 (block (type $t) i32.add) drop drop))",
        true,
    ),
    (
        "direct calls",
        "(module (func $a (param i32 i32 i32) (result i32) i32.const 0) \
         (func i32.const 1 i32.const 2 i32.const 3 call $a drop) (func call 1))",
        true,
    ),
    (
        "indirect call",
        "(module (type $t (func (param i32 i32) (result i32))) (table 2 funcref) \
         (func i32.const 1 i32.const 2 i32.const 0 call_indirect (type $t) drop))",
        true,
    ),
    (
        "import call",
        "(module (import \"env\" \"f\" (func $f (param i64 i64) (result i64))) \
         (func i64.const 1 i64.const 2 call $f drop))",
        true,
    ),
    (
        "memory operators",
        "(module (memory 1) (func (local i32) i32.const 0 i64.const 7 i64.store \
         i32.const 8 i32.load8_u local.set 0 memory.size drop i32.const 0 memory.grow drop))",
        true,
    ),
    (
        "select",
        "(module (func i64.const 1 i64.const 2 i32.const 1 select drop))",
        true,
    ),
    (
        "div and rotate",
        "(module (func (param i64 i32) local.get 0 i64.const 3 i64.div_u drop \
         local.get 0 local.get 0 i64.rotr drop local.get 1 i32.clz drop))",
        true,
    ),
    (
        "br_table",
        "(module (func (block (block i32.const 0 br_table 0 1) i32.const 1 i32.const 2 drop drop)))",
        false,
    ),
    (
        "code after return",
        "(module (func return i32.const 1 i32.const 2 i32.const 3 drop drop drop))",
        false,
    ),
    (
        "code after unreachable",
        "(module (func unreachable i32.const 1 i32.const 2 drop drop))",
        false,
    ),
    (
        "unreachable inner block",
        "(module (func (block (block br 1 i32.const 1 i32.const 2 drop drop) \
         i32.const 1 i32.const 2 i32.const 3 drop drop drop)))",
        false,
    ),
    (
        "reference types",
        "(module (func ref.null func ref.is_null drop ref.func 0 drop) (elem declare func 0))",
        true,
    ),
    (
        "many functions",
        "(module (func (param i32) local.get 0 drop) (func (local i64 i64) i64.const 1 drop) \
         (func (param i32 i32) (local i32) local.get 0 local.get 1 i32.add drop) (func))",
        true,
    ),
];

fn weights(wasm: &[u8]) -> Result<Vec<u64>, String> {
    frame_weights(wasm, StackModelVersion::V1_0)
}

fn module(wat: &str) -> Vec<u8> {
    wat::parse_bytes(wat.as_bytes()).unwrap().to_vec()
}

const GOLDEN_PATH: &str = "tests/golden/stack_weights_v1_0.txt";

fn golden_text() -> String {
    let mut text = String::from(
        "# Frame weights of stack model V1_0 for a fixed set of modules (see wasmer_stack_frames_golden.rs).\n\
         # A change here is a change of the consensus rule: a new model version, not an update.\n",
    );
    for (name, wat, _) in MODULES {
        let list: Vec<String> = weights(&module(wat))
            .unwrap_or_else(|e| panic!("{name}: {e}"))
            .iter()
            .map(u64::to_string)
            .collect();
        text += &format!("{name}: {}\n", list.join(" "));
    }
    text
}

#[test]
fn golden_frame_weights_of_model_v1_0() {
    let actual = golden_text();
    let path = format!("{}/{GOLDEN_PATH}", env!("CARGO_MANIFEST_DIR"));
    if std::env::var("UPDATE_GOLDEN").is_ok() {
        std::fs::write(&path, &actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(
        expected, actual,
        "the frame weights changed: this is a change of the consensus rule. If it is deliberate \
         (a new model version), regenerate with UPDATE_GOLDEN=1"
    );
}

// --- the oracle

/// The highest operand-stack height before an operator, for each function, by the validator of a
/// recent wasmparser. `None` if that validator refuses the module.
fn oracle_heights(wasm: &[u8]) -> Option<Vec<u64>> {
    let mut validator = oracle::Validator::new();
    let mut heights = Vec::new();
    for payload in oracle::Parser::new(0).parse_all(wasm) {
        let payload = payload.ok()?;
        match payload {
            oracle::Payload::CodeSectionEntry(body) => {
                let mut func = validator
                    .code_section_entry(&body)
                    .ok()?
                    .into_validator(Default::default());
                let mut locals = body.get_locals_reader().ok()?;
                for _ in 0..locals.get_count() {
                    let offset = locals.original_position();
                    let (count, ty) = locals.read().ok()?;
                    func.define_locals(offset, count, ty).ok()?;
                }
                let mut operators = body.get_operators_reader().ok()?;
                let mut height = 0u32;
                while !operators.eof() {
                    let offset = operators.original_position();
                    let operator = operators.read().ok()?;
                    height = height.max(func.operand_stack_height());
                    func.op(offset, &operator).ok()?;
                }
                // after the `end` of the function: its results (also when the code before it was
                // unreachable, where the pre-operator heights do not show them)
                height = height.max(func.operand_stack_height());
                heights.push(height as u64);
            }
            other => {
                validator.payload(&other).ok()?;
            }
        }
    }
    Some(heights)
}

/// A model whose weight of a function is its operand-stack height.
fn height_model() -> StackModel {
    StackModel {
        max_weight: 0,
        limits: FunctionLimits::NONE,
        frame_base: 0,
        frame_per_param: 0,
        frame_per_local: 0,
        frame_per_value: 1,
    }
}

#[test]
fn oracle_operand_stack_heights_of_the_golden_modules() {
    for (name, wat, exact) in MODULES {
        let wasm = module(wat);
        let ours =
            frame_weights_with_model(&wasm, StackModelVersion::V1_0, height_model()).unwrap();
        let theirs = oracle_heights(&wasm)
            .unwrap_or_else(|| panic!("{name}: the validator of the oracle refuses the module"));
        assert_eq!(ours.len(), theirs.len(), "{name}");
        for (a, b) in ours.iter().zip(&theirs) {
            assert!(a <= b, "{name}: calculator {a} over validator {b}");
            if *exact {
                assert_eq!(
                    a, b,
                    "{name}: heights differ in code without unreachable parts"
                );
            }
        }
    }
}

/// Over a directory of `.wasm` files (the code pool). Never higher than the validator; counts the
/// functions where it is lower (unreachable code).
#[test]
#[ignore]
fn oracle_over_a_directory() {
    let dir = std::env::var("ORACLE_WASM_DIR").expect("ORACLE_WASM_DIR");
    let limit: usize = std::env::var("ORACLE_LIMIT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(usize::MAX);
    let (mut modules, mut functions, mut lower, mut skipped) = (0usize, 0usize, 0usize, 0usize);
    for entry in std::fs::read_dir(dir).unwrap().flatten().take(limit) {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "wasm") {
            continue;
        }
        let wasm = std::fs::read(&path).unwrap();
        let (Some(theirs), Ok(ours)) = (
            oracle_heights(&wasm),
            frame_weights_with_model(&wasm, StackModelVersion::V1_0, height_model()),
        ) else {
            skipped += 1;
            continue;
        };
        assert_eq!(ours.len(), theirs.len(), "{}", path.display());
        modules += 1;
        for (a, b) in ours.iter().zip(&theirs) {
            functions += 1;
            assert!(
                a <= b,
                "{}: calculator {a} over validator {b}",
                path.display()
            );
            lower += (a < b) as usize;
        }
    }
    println!(
        "{modules} modules, {functions} functions, {lower} lower than the validator (unreachable \
         code), {skipped} modules skipped (not accepted by one of the two)"
    );
}
