//! The wasmer side of the frame weights: reads a module with wasmparser and feeds what it finds,
//! as stack effects and indices, to the engine-agnostic `FrameTableBuilder` of the executor crate
//! (module `stack_model`), which holds the algorithm and the model.
//!
//! The only engine-specific parts are the table from wasmparser operators to stack effects
//! (generated, `wasmer_stack_effects`) and the operands that an effect needs: the type of a block,
//! the index of a called function.
//!
//! The module is expected to be valid. For anything that is not, the functions return an error
//! (never panic): the compiler's own validation rejects such modules, and a module without a frame
//! table is never compiled with stack limits on. A valid module with a function over the limits of
//! the model gets a `StackModelError::LimitExceeded`, as soon as the limit is crossed.

use crate::executor_interface::{
    BlockType, FrameTableBuilder, ModuleStackModel, StackEffect, StackModelError, StackModelVersion,
};
use crate::wasmer_stack_effects::stack_effect;
use wasmparser::{
    FunctionBody, ImportSectionEntryType, Operator, Parser, Payload, Type, TypeDef, TypeOrFuncType,
};

/// Reads the sections of a module in the order they appear (types, imports, functions, code) and
/// computes one weight per function body.
#[derive(Debug)]
pub(crate) struct FrameTableBuilderAdapter {
    version: StackModelVersion,
    builder: FrameTableBuilder,
}

impl FrameTableBuilderAdapter {
    /// `None` when the version is `Unconstrained`: there is no model to weigh with.
    pub(crate) fn new(version: StackModelVersion) -> Option<Self> {
        Some(FrameTableBuilderAdapter {
            version,
            builder: FrameTableBuilder::new(version)?,
        })
    }

    /// For a model that is not one of the released ones (tools and tests, for example one that
    /// gives the operand stack height itself as the weight). `version` selects the stack effects.
    pub(crate) fn with_model(
        version: StackModelVersion,
        model: crate::executor_interface::StackModel,
    ) -> Self {
        FrameTableBuilderAdapter {
            version,
            builder: FrameTableBuilder::with_model(model),
        }
    }

    pub(crate) fn add_type(&mut self, params: usize, results: usize) {
        self.builder.add_type(params, results);
    }

    /// An imported function. Imports come before the defined functions in the index space.
    pub(crate) fn add_imported_function(&mut self, type_index: u32) {
        self.builder.add_imported_function(type_index);
    }

    /// A function that the module defines (an entry of the function section).
    pub(crate) fn add_defined_function(&mut self, type_index: u32) {
        self.builder.add_defined_function(type_index);
    }

    /// Feeds the next function body of the code section.
    pub(crate) fn add_body(&mut self, body: &FunctionBody) -> Result<(), StackModelError> {
        let locals = declared_locals(body)?;
        self.builder.begin_function(locals)?;
        self.feed_operators(body)
    }

    fn feed_operators(&mut self, body: &FunctionBody) -> Result<(), StackModelError> {
        let mut operators = body.get_operators_reader().map_err(malformed)?;
        while !operators.eof() {
            let operator = operators.read().map_err(malformed)?;
            self.feed(&operator)?;
        }
        Ok(())
    }

    /// The table, once every body has been added.
    pub(crate) fn finish(self) -> Result<ModuleStackModel, StackModelError> {
        let model = *self.builder.model();
        let frame_table = self.builder.finish()?;
        Ok(ModuleStackModel { model, frame_table })
    }

    fn feed(&mut self, operator: &Operator) -> Result<(), StackModelError> {
        let effect = stack_effect(self.version, operator).ok_or_else(|| {
            StackModelError::malformed(format!("no stack effect for operator {operator:?}"))
        })?;
        let builder = &mut self.builder;
        match (effect, operator) {
            (StackEffect::Fixed { pops, pushes }, _) => builder.fixed(pops, pushes),
            (StackEffect::Block, Operator::Block { ty }) => builder.block(block_type(ty)),
            (StackEffect::Loop, Operator::Loop { ty }) => builder.loop_(block_type(ty)),
            (StackEffect::If, Operator::If { ty }) => builder.if_(block_type(ty)),
            (StackEffect::Else, _) => builder.else_(),
            (StackEffect::End, _) => builder.end(),
            (StackEffect::Branch, _) => builder.branch(),
            (StackEffect::Call, Operator::Call { function_index }) => builder.call(*function_index),
            (StackEffect::CallIndirect, Operator::CallIndirect { index, .. }) => {
                builder.call_indirect(*index)
            }
            _ => Err(StackModelError::malformed(format!(
                "stack effect {effect:?} does not match {operator:?}"
            ))),
        }
    }
}

/// Reads a whole module and returns its frame table under the model of the adapter.
pub(crate) fn weigh_module(
    mut adapter: FrameTableBuilderAdapter,
    wasm: &[u8],
) -> Result<ModuleStackModel, StackModelError> {
    for payload in Parser::new(0).parse_all(wasm) {
        match payload.map_err(malformed)? {
            Payload::TypeSection(mut reader) => {
                for _ in 0..reader.get_count() {
                    if let TypeDef::Func(f) = reader.read().map_err(malformed)? {
                        adapter.add_type(f.params.len(), f.returns.len());
                    }
                }
            }
            Payload::ImportSection(mut reader) => {
                for _ in 0..reader.get_count() {
                    if let ImportSectionEntryType::Function(t) =
                        reader.read().map_err(malformed)?.ty
                    {
                        adapter.add_imported_function(t);
                    }
                }
            }
            Payload::FunctionSection(mut reader) => {
                for _ in 0..reader.get_count() {
                    adapter.add_defined_function(reader.read().map_err(malformed)?);
                }
            }
            Payload::CodeSectionEntry(body) => adapter.add_body(&body)?,
            _ => {}
        }
    }
    adapter.finish()
}

/// A parse error of the module.
fn malformed(error: impl std::fmt::Display) -> StackModelError {
    StackModelError::malformed(error.to_string())
}

/// The number of locals that a body declares (params excluded).
fn declared_locals(body: &FunctionBody) -> Result<u64, StackModelError> {
    let mut reader = body.get_locals_reader().map_err(malformed)?;
    let mut locals: u64 = 0;
    for _ in 0..reader.get_count() {
        let (count, _) = reader.read().map_err(malformed)?;
        locals = locals.saturating_add(count as u64);
    }
    Ok(locals)
}

fn block_type(ty: &TypeOrFuncType) -> BlockType {
    match ty {
        TypeOrFuncType::Type(Type::EmptyBlockType) => BlockType::Empty,
        TypeOrFuncType::Type(_) => BlockType::Value,
        TypeOrFuncType::FuncType(type_index) => BlockType::Function(*type_index),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::executor_interface::{FrameTable, FunctionLimits, StackModel};

    /// The frame table of a wat module.
    fn table(wat: &str) -> Result<FrameTable, String> {
        let wasm = wat::parse_bytes(wat.as_bytes()).map_err(|e| e.to_string())?;
        let adapter = FrameTableBuilderAdapter::new(StackModelVersion::V1_0).unwrap();
        weigh_module(adapter, &wasm)
            .map(|module| module.frame_table)
            .map_err(|e| e.to_string())
    }

    fn weight(params: u64, locals: u64, hmax: u64) -> u64 {
        let model = StackModel::of_version(StackModelVersion::V1_0).unwrap();
        model.frame_base
            + model.frame_per_param * params
            + model.frame_per_local * locals
            + model.frame_per_value * hmax
    }

    #[test]
    fn disabled_version_has_no_model() {
        assert!(FrameTableBuilderAdapter::new(StackModelVersion::Unconstrained).is_none());
    }

    #[test]
    fn model_constants_of_v1_0() {
        // the consensus values: a change here is a new stack model version
        assert_eq!(
            StackModel::of_version(StackModelVersion::V1_0),
            Some(StackModel {
                max_weight: 262144,
                limits: FunctionLimits {
                    max_frame_weight: 65536,
                    max_control_depth: 1024,
                    max_open_block_state: 262144,
                },
                frame_base: 80,
                frame_per_param: 16,
                frame_per_local: 8,
                frame_per_value: 16,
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
        assert!(table("(module (func (result i32) f32.const 1.0 i32.trunc_f32_s))").is_err());
    }
}
