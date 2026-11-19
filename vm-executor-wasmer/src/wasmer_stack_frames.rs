//! The frame weight of every function of a module: how much native stack one call level of the
//! function is assumed to use. A consensus rule: it depends on the wasm bytes and on the stack
//! model version (generated from `wasm_stack_model_v*.txt` in the Go VM's generator), and on
//! nothing else, so every node computes the same numbers, whatever engine or wasmparser version
//! it runs.
//!
//! ```text
//! weight(F) = FRAME_BASE + FRAME_PER_PARAM * params(F) + FRAME_PER_LOCAL * locals(F)
//!                        + FRAME_PER_VALUE * hmax(F)
//! ```
//!
//! `hmax(F)` is the highest operand-stack height of `F` in reachable code. The height is computed
//! here, with the stack effect of each operator from the generated `wasmer_stack_weight`, and not
//! taken from a validator (the validator's version changes with the engine). Code that cannot run,
//! after `br`, `br_table`, `return` or `unreachable` up to the end of the block, does not count:
//! the height is meaningless there.
//!
//! The module is expected to be valid. For anything that is not, the functions return an error
//! (never panic): the compiler's own validation rejects such modules, and a module without a frame
//! table is never compiled with stack limits on.

use crate::executor_interface::StackModelVersion;
use crate::wasmer_stack_weight::{StackEffect, StackModel, stack_effect, stack_model};
use wasmparser::{FunctionBody, Operator, Type, TypeOrFuncType};

/// Params and results of a function type.
#[derive(Debug, Clone, Copy)]
struct Arity {
    params: u32,
    results: u32,
}

/// Collects what the weights need from the sections of a module, in the order the sections
/// appear (types, imports, functions), then computes one weight per function body.
#[derive(Debug)]
pub(crate) struct FrameWeights {
    version: StackModelVersion,
    model: StackModel,
    types: Vec<Arity>,
    imported_functions: Vec<u32>,
    defined_functions: Vec<u32>,
    weights: Vec<u64>,
}

/// The frame weights of a module, one per defined function, in code section order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FrameTable {
    pub weights: Vec<u64>,
}

impl FrameTable {
    /// The weight of the heaviest function: the stack that the running (innermost) function can
    /// use without having made any call yet, which the counters do not include.
    pub(crate) fn allowance(&self) -> u64 {
        self.weights.iter().copied().max().unwrap_or(0)
    }
}

impl FrameWeights {
    /// `None` when the version is `Disabled`: there is no model to weigh with.
    pub(crate) fn new(version: StackModelVersion) -> Option<Self> {
        Some(FrameWeights {
            version,
            model: stack_model(version)?,
            types: Vec::new(),
            imported_functions: Vec::new(),
            defined_functions: Vec::new(),
            weights: Vec::new(),
        })
    }

    pub(crate) fn add_type(&mut self, params: usize, results: usize) {
        self.types.push(Arity {
            params: params as u32,
            results: results as u32,
        });
    }

    /// An imported function. Imports come before the defined functions in the index space.
    pub(crate) fn add_imported_function(&mut self, type_index: u32) {
        self.imported_functions.push(type_index);
    }

    /// A function that the module defines (an entry of the function section).
    pub(crate) fn add_defined_function(&mut self, type_index: u32) {
        self.defined_functions.push(type_index);
    }

    /// Computes the weight of the next function body of the code section.
    pub(crate) fn add_body(&mut self, body: &FunctionBody) -> Result<(), String> {
        let type_index = *self
            .defined_functions
            .get(self.weights.len())
            .ok_or("code section entry without a function")?;
        let weight = self.function_weight(type_index, body)?;
        self.weights.push(weight);
        Ok(())
    }

    /// The table, once every body has been added.
    pub(crate) fn finish(self) -> Result<FrameTable, String> {
        if self.weights.len() != self.defined_functions.len() {
            return Err("function section and code section differ in length".to_string());
        }
        Ok(FrameTable {
            weights: self.weights,
        })
    }

    fn arity(&self, type_index: u32) -> Result<Arity, String> {
        self.types
            .get(type_index as usize)
            .copied()
            .ok_or_else(|| format!("type index {type_index} out of range"))
    }

    /// The type of any function of the index space.
    fn function_arity(&self, function_index: u32) -> Result<Arity, String> {
        let index = function_index as usize;
        let type_index = match self.imported_functions.get(index) {
            Some(t) => *t,
            None => *self
                .defined_functions
                .get(index - self.imported_functions.len())
                .ok_or_else(|| format!("function index {function_index} out of range"))?,
        };
        self.arity(type_index)
    }

    fn block_arity(&self, ty: &TypeOrFuncType) -> Result<Arity, String> {
        match ty {
            TypeOrFuncType::Type(Type::EmptyBlockType) => Ok(Arity {
                params: 0,
                results: 0,
            }),
            TypeOrFuncType::Type(_) => Ok(Arity {
                params: 0,
                results: 1,
            }),
            TypeOrFuncType::FuncType(type_index) => self.arity(*type_index),
        }
    }

    fn function_weight(&self, type_index: u32, body: &FunctionBody) -> Result<u64, String> {
        let signature = self.arity(type_index)?;

        let mut locals_reader = body.get_locals_reader().map_err(|e| e.to_string())?;
        let mut locals: u64 = 0;
        for _ in 0..locals_reader.get_count() {
            let (count, _) = locals_reader.read().map_err(|e| e.to_string())?;
            locals = locals.saturating_add(count as u64);
        }

        let hmax = self.max_operand_height(signature, body)?;

        let model = &self.model;
        Ok(model
            .frame_base
            .saturating_add(
                model
                    .frame_per_param
                    .saturating_mul(signature.params as u64),
            )
            .saturating_add(model.frame_per_local.saturating_mul(locals))
            .saturating_add(model.frame_per_value.saturating_mul(hmax as u64)))
    }

    /// The highest operand-stack height of the function in reachable code.
    fn max_operand_height(&self, signature: Arity, body: &FunctionBody) -> Result<u32, String> {
        let mut operators = body.get_operators_reader().map_err(|e| e.to_string())?;

        let mut height: u32 = 0;
        let mut hmax: u32 = 0;
        let mut reachable = true;
        // the function body is the outermost block
        let mut frames = vec![Frame {
            base: 0,
            params: 0,
            results: signature.results,
            entry_reachable: true,
        }];

        while !operators.eof() {
            let operator = operators.read().map_err(|e| e.to_string())?;
            let effect = stack_effect(self.version, &operator)
                .ok_or_else(|| format!("no stack effect for operator {operator:?}"))?;

            match effect {
                StackEffect::Block | StackEffect::Loop | StackEffect::If => {
                    let arity = self.block_ty(&operator)?;
                    if reachable {
                        if matches!(effect, StackEffect::If) {
                            height = pop(height, 1)?;
                        }
                        frames.push(Frame {
                            base: pop(height, arity.params)?,
                            params: arity.params,
                            results: arity.results,
                            entry_reachable: true,
                        });
                    } else {
                        frames.push(Frame {
                            base: 0,
                            params: arity.params,
                            results: arity.results,
                            entry_reachable: false,
                        });
                    }
                }
                StackEffect::Else => {
                    let frame = frames.last().ok_or("`else` outside of a block")?;
                    if frame.entry_reachable {
                        height = frame.base + frame.params;
                        reachable = true;
                    }
                }
                StackEffect::End => {
                    let frame = frames.pop().ok_or("`end` outside of a block")?;
                    reachable = frame.entry_reachable;
                    if reachable {
                        height = frame.base + frame.results;
                        hmax = hmax.max(height);
                    }
                    if frames.is_empty() {
                        break;
                    }
                }
                StackEffect::Branch => reachable = false,
                StackEffect::Fixed { pops, pushes } => {
                    if reachable {
                        height = pop(height, pops)? + pushes;
                        hmax = hmax.max(height);
                    }
                }
                StackEffect::Call | StackEffect::CallIndirect => {
                    if reachable {
                        let (arity, extra_pops) = match operator {
                            Operator::Call { function_index } => {
                                (self.function_arity(function_index)?, 0)
                            }
                            Operator::CallIndirect { index, .. } => (self.arity(index)?, 1),
                            _ => return Err("not a call".to_string()),
                        };
                        height = pop(height, arity.params + extra_pops)? + arity.results;
                        hmax = hmax.max(height);
                    }
                }
            }
        }

        if !frames.is_empty() {
            return Err("function body without its final `end`".to_string());
        }
        Ok(hmax)
    }

    fn block_ty(&self, operator: &Operator) -> Result<Arity, String> {
        match operator {
            Operator::Block { ty } | Operator::Loop { ty } | Operator::If { ty } => {
                self.block_arity(ty)
            }
            _ => Err("not a block".to_string()),
        }
    }
}

/// One open block: where its operand stack starts, and what it takes and gives.
#[derive(Debug)]
struct Frame {
    /// Operand-stack height below the block's own values (its params excluded).
    base: u32,
    params: u32,
    results: u32,
    /// Whether the code that opened the block was reachable. When it was not, nothing inside the
    /// block counts either.
    entry_reachable: bool,
}

/// `height - count`, as an error instead of an underflow.
fn pop(height: u32, count: u32) -> Result<u32, String> {
    height
        .checked_sub(count)
        .ok_or_else(|| "operand stack underflow".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use wasmparser::{Parser, Payload, TypeDef};

    /// The frame table of a wat module, by the same pass as the module check.
    fn table(wat: &str) -> Result<FrameTable, String> {
        let wasm = wasmer::wat2wasm(wat.as_bytes()).map_err(|e| e.to_string())?;
        let mut weights = FrameWeights::new(StackModelVersion::V1_0).unwrap();
        for payload in Parser::new(0).parse_all(&wasm) {
            match payload.map_err(|e| e.to_string())? {
                Payload::TypeSection(mut reader) => {
                    for _ in 0..reader.get_count() {
                        if let TypeDef::Func(f) = reader.read().map_err(|e| e.to_string())? {
                            weights.add_type(f.params.len(), f.returns.len());
                        }
                    }
                }
                Payload::ImportSection(mut reader) => {
                    for _ in 0..reader.get_count() {
                        if let wasmparser::ImportSectionEntryType::Function(t) =
                            reader.read().map_err(|e| e.to_string())?.ty
                        {
                            weights.add_imported_function(t);
                        }
                    }
                }
                Payload::FunctionSection(mut reader) => {
                    for _ in 0..reader.get_count() {
                        weights.add_defined_function(reader.read().map_err(|e| e.to_string())?);
                    }
                }
                Payload::CodeSectionEntry(body) => weights.add_body(&body)?,
                _ => {}
            }
        }
        weights.finish()
    }

    fn weight(params: u64, locals: u64, hmax: u64) -> u64 {
        let model = stack_model(StackModelVersion::V1_0).unwrap();
        model.frame_base
            + model.frame_per_param * params
            + model.frame_per_local * locals
            + model.frame_per_value * hmax
    }

    #[test]
    fn disabled_version_has_no_model() {
        assert!(FrameWeights::new(StackModelVersion::Disabled).is_none());
    }

    #[test]
    fn model_constants_of_v1_0() {
        // the consensus values: a change here is a new stack model version
        assert_eq!(
            stack_model(StackModelVersion::V1_0),
            Some(StackModel {
                frame_base: 80,
                frame_per_param: 16,
                frame_per_local: 8,
                frame_per_value: 16,
                max_weight: 262144,
                host_call_weight: 0,
            })
        );
    }

    /// The weight of the single function of a module made of this function.
    fn single(function: &str) -> u64 {
        let t = table(&format!("(module (memory 1) {function})")).unwrap();
        assert_eq!(t.weights.len(), 1);
        t.weights[0]
    }

    #[test]
    fn empty_function() {
        assert_eq!(single("(func)"), weight(0, 0, 0));
    }

    #[test]
    fn params_and_locals_count() {
        assert_eq!(
            single("(func (param i32 i64) (local i32 i32 i64))"),
            weight(2, 3, 0)
        );
    }

    #[test]
    fn binary_operator_pops_two_and_pushes_one() {
        // heights: 1, 2, 1, then dropped to 0
        assert_eq!(
            single("(func i32.const 1 i32.const 2 i32.add drop)"),
            weight(0, 0, 2)
        );
    }

    #[test]
    fn values_live_at_the_same_time_set_the_height() {
        assert_eq!(
            single(
                "(func i32.const 1 i32.const 2 i32.const 3 i32.const 4 \
                 drop drop drop drop)"
            ),
            weight(0, 0, 4)
        );
    }

    #[test]
    fn results_stay_on_the_stack() {
        assert_eq!(single("(func (result i32) i32.const 1)"), weight(0, 0, 1));
    }

    #[test]
    fn calls_pop_params_and_push_results() {
        // $callee takes 3 and returns 1: height 3 at the call, 1 after it
        let t = table(
            "(module
               (func $callee (param i32 i32 i32) (result i32) i32.const 0)
               (func i32.const 1 i32.const 2 i32.const 3 call $callee drop))",
        )
        .unwrap();
        assert_eq!(t.weights[1], weight(0, 0, 3));
    }

    #[test]
    fn call_of_an_import_uses_the_import_type() {
        let t = table(
            "(module
               (import \"env\" \"f\" (func $f (param i32 i32) (result i32)))
               (func i32.const 1 i32.const 2 call $f drop))",
        )
        .unwrap();
        assert_eq!(t.weights, vec![weight(0, 0, 2)]);
    }

    #[test]
    fn call_indirect_also_pops_the_table_index() {
        let t = table(
            "(module
               (type $t (func (param i32) (result i32)))
               (table 1 funcref)
               (func i32.const 7 i32.const 0 call_indirect (type $t) drop))",
        )
        .unwrap();
        assert_eq!(t.weights, vec![weight(0, 0, 2)]);
    }

    #[test]
    fn block_results_are_pushed_at_the_end() {
        // inside the block the height is 1, after its end it is 2 (the first value is still there)
        assert_eq!(
            single(
                "(func i32.const 1 (block (result i32) i32.const 2) \
                 i32.const 3 drop drop drop)"
            ),
            weight(0, 0, 3)
        );
    }

    #[test]
    fn if_pops_its_condition_and_else_restarts_the_branch() {
        // then: 1 + 2 live values; else: 1 + 1 live value; the condition is popped by `if`
        assert_eq!(
            single(
                "(func i32.const 1 i32.const 1 \
                   (if (result i32) \
                     (then i32.const 5 i32.const 6 i32.add) \
                     (else i32.const 7)) \
                   drop drop)"
            ),
            weight(0, 0, 3)
        );
    }

    #[test]
    fn code_after_a_branch_does_not_count() {
        // after `br 0` the code up to `end` is unreachable: its pushes are ignored
        assert_eq!(
            single(
                "(func (block br 0 i32.const 1 i32.const 2 i32.const 3 i32.const 4 \
                 drop drop drop drop))"
            ),
            weight(0, 0, 0)
        );
    }

    #[test]
    fn code_after_return_and_unreachable_does_not_count() {
        assert_eq!(
            single("(func return i32.const 1 i32.const 2 drop drop)"),
            weight(0, 0, 0)
        );
        assert_eq!(
            single("(func unreachable i32.const 1 i32.const 2 drop drop)"),
            weight(0, 0, 0)
        );
    }

    #[test]
    fn the_block_after_an_unreachable_one_is_reachable_again() {
        // the inner block is unreachable inside, but code after its `end` runs when the outer
        // block was entered normally
        assert_eq!(
            single(
                "(func (block (block br 1 i32.const 1 i32.const 2 drop drop) \
                 i32.const 1 i32.const 2 i32.const 3 drop drop drop))"
            ),
            weight(0, 0, 3)
        );
    }

    #[test]
    fn blocks_opened_in_unreachable_code_are_matched() {
        assert_eq!(
            single(
                "(func return (block (loop (if (i32.const 1) (then nop) (else nop)))) \
                 i32.const 1 drop)"
            ),
            weight(0, 0, 0)
        );
    }

    #[test]
    fn loops_do_not_grow_the_height() {
        assert_eq!(
            single(
                "(func (local i32) (loop \
                   local.get 0 i32.const 1 i32.add local.set 0 \
                   local.get 0 br_if 0))"
            ),
            weight(0, 1, 2)
        );
    }

    #[test]
    fn select_pops_three_and_pushes_one() {
        assert_eq!(
            single("(func i32.const 1 i32.const 2 i32.const 3 select drop)"),
            weight(0, 0, 3)
        );
    }

    #[test]
    fn reference_type_operators_have_stack_effects() {
        // allowed by opcode V1_0 and accepted by the compiler, so they must be weighed
        assert_eq!(
            single("(func ref.null func ref.is_null drop ref.func 0 drop)"),
            weight(0, 0, 1)
        );
    }

    #[test]
    fn the_allowance_is_the_heaviest_function() {
        let t = table("(module (func) (func (local i64 i64 i64)) (func (param i32)))").unwrap();
        assert_eq!(
            t.weights,
            vec![weight(0, 0, 0), weight(0, 3, 0), weight(1, 0, 0)]
        );
        assert_eq!(t.allowance(), weight(0, 3, 0));
    }

    #[test]
    fn an_operator_without_a_stack_effect_is_an_error() {
        let wasm = wasmer::wat2wasm(b"(module (func (result i32) f32.const 1.0 i32.trunc_f32_s))")
            .unwrap();
        let mut weights = FrameWeights::new(StackModelVersion::V1_0).unwrap();
        let mut failed = false;
        for payload in Parser::new(0).parse_all(&wasm) {
            match payload.unwrap() {
                Payload::TypeSection(mut r) => {
                    for _ in 0..r.get_count() {
                        if let TypeDef::Func(f) = r.read().unwrap() {
                            weights.add_type(f.params.len(), f.returns.len());
                        }
                    }
                }
                Payload::FunctionSection(mut r) => {
                    for _ in 0..r.get_count() {
                        weights.add_defined_function(r.read().unwrap());
                    }
                }
                Payload::CodeSectionEntry(body) => failed = weights.add_body(&body).is_err(),
                _ => {}
            }
        }
        assert!(failed);
    }
}
