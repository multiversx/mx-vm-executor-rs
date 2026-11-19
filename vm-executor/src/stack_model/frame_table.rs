use super::{StackModel, StackModelVersion};

/// A module that the frame weights cannot be computed for: malformed, or not in the order the
/// builder expects. The engine's own validation rejects such modules; the builder never panics on
/// them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackModelError(String);

impl StackModelError {
    fn new(message: impl Into<String>) -> Self {
        StackModelError(message.into())
    }
}

impl std::fmt::Display for StackModelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for StackModelError {}

/// The frame weights of a module, one per defined function, in code section order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameTable {
    pub weights: Vec<u64>,
}

impl FrameTable {
    /// The weight of the heaviest function: the stack that the running (innermost) function can
    /// use without having made any call yet, which the counters do not include.
    pub fn allowance(&self) -> u64 {
        self.weights.iter().copied().max().unwrap_or(0)
    }
}

/// The type of a block (`block`, `loop`, `if`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockType {
    /// No params, no result.
    Empty,
    /// No params, one result.
    Value,
    /// Params and results of a function type, by type index (multi-value).
    Function(u32),
}

/// Params and results of a function type.
#[derive(Debug, Clone, Copy)]
struct Arity {
    params: u32,
    results: u32,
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

/// A function body being fed.
#[derive(Debug)]
struct OpenFunction {
    params: u32,
    locals: u64,
    height: u32,
    hmax: u32,
    reachable: bool,
    /// The function body is the outermost block.
    frames: Vec<Frame>,
}

/// Computes the [`FrameTable`] of a module from what the engine reads of it, in order:
///
/// 1. the function types (`add_type`), then the imported functions, then the defined functions
///    (`add_imported_function`, `add_defined_function`), in the order of the module's sections;
/// 2. for every defined function, in code section order: `begin_function` with its number of
///    declared locals, one call per operator (`fixed`, `block`, `loop_`, `if_`, `else_`, `end`,
///    `branch`, `call`, `call_indirect`), the last one being the `end` that closes the function;
/// 3. `finish`.
///
/// Reachable heights only: after `branch` the code up to the end of the block is unreachable, and
/// the builder ignores it (but keeps track of the blocks opened in it).
#[derive(Debug)]
pub struct FrameTableBuilder {
    model: StackModel,
    types: Vec<Arity>,
    imported_functions: Vec<u32>,
    defined_functions: Vec<u32>,
    weights: Vec<u64>,
    open: Option<OpenFunction>,
}

impl FrameTableBuilder {
    /// `None` when the version is `Unconstrained`: there is no model to weigh with.
    pub fn new(version: StackModelVersion) -> Option<Self> {
        Some(Self::with_model(StackModel::of_version(version)?))
    }

    /// For a model that is not one of the released versions (tests).
    pub fn with_model(model: StackModel) -> Self {
        FrameTableBuilder {
            model,
            types: Vec::new(),
            imported_functions: Vec::new(),
            defined_functions: Vec::new(),
            weights: Vec::new(),
            open: None,
        }
    }

    pub fn model(&self) -> &StackModel {
        &self.model
    }

    pub fn add_type(&mut self, params: usize, results: usize) {
        self.types.push(Arity {
            params: params as u32,
            results: results as u32,
        });
    }

    /// An imported function. Imports come before the defined functions in the index space.
    pub fn add_imported_function(&mut self, type_index: u32) {
        self.imported_functions.push(type_index);
    }

    /// A function that the module defines (an entry of the function section).
    pub fn add_defined_function(&mut self, type_index: u32) {
        self.defined_functions.push(type_index);
    }

    /// Starts the next defined function, with the number of locals that its body declares (params
    /// excluded).
    pub fn begin_function(&mut self, locals: u64) -> Result<(), StackModelError> {
        if self.open.is_some() {
            return Err(StackModelError::new("function begun inside a function"));
        }
        let type_index = *self
            .defined_functions
            .get(self.weights.len())
            .ok_or_else(|| StackModelError::new("function body without a function"))?;
        let signature = self.arity(type_index)?;
        self.open = Some(OpenFunction {
            params: signature.params,
            locals,
            height: 0,
            hmax: 0,
            reachable: true,
            frames: vec![Frame {
                base: 0,
                params: 0,
                results: signature.results,
                entry_reachable: true,
            }],
        });
        Ok(())
    }

    /// An operator that pops, then pushes, a fixed number of values.
    pub fn fixed(&mut self, pops: u32, pushes: u32) -> Result<(), StackModelError> {
        let function = self.function()?;
        if function.reachable {
            function.height = pop(function.height, pops)? + pushes;
            function.hmax = function.hmax.max(function.height);
        }
        Ok(())
    }

    pub fn block(&mut self, ty: BlockType) -> Result<(), StackModelError> {
        self.open_block(ty, false)
    }

    pub fn loop_(&mut self, ty: BlockType) -> Result<(), StackModelError> {
        self.open_block(ty, false)
    }

    /// `if` pops its condition first.
    pub fn if_(&mut self, ty: BlockType) -> Result<(), StackModelError> {
        self.open_block(ty, true)
    }

    pub fn else_(&mut self) -> Result<(), StackModelError> {
        let function = self.function()?;
        let frame = function
            .frames
            .last()
            .ok_or_else(|| StackModelError::new("`else` outside of a block"))?;
        if frame.entry_reachable {
            function.height = frame.base + frame.params;
            function.reachable = true;
        }
        Ok(())
    }

    /// Closes the innermost block. The one that closes the function finishes it.
    pub fn end(&mut self) -> Result<(), StackModelError> {
        let function = self.function()?;
        let frame = function
            .frames
            .pop()
            .ok_or_else(|| StackModelError::new("`end` outside of a block"))?;
        function.reachable = frame.entry_reachable;
        if function.reachable {
            function.height = frame.base + frame.results;
            function.hmax = function.hmax.max(function.height);
        }
        if function.frames.is_empty() {
            self.finish_function();
        }
        Ok(())
    }

    /// `br`, `br_table`, `return`, `unreachable`: the code up to the end of the block cannot run.
    pub fn branch(&mut self) -> Result<(), StackModelError> {
        self.function()?.reachable = false;
        Ok(())
    }

    /// A call of the function with this index (imports first, then the defined functions).
    pub fn call(&mut self, function_index: u32) -> Result<(), StackModelError> {
        let arity = self.function_arity(function_index)?;
        self.call_arity(arity, 0)
    }

    /// A call through a table, with the type index of the signature. The table index is popped too.
    pub fn call_indirect(&mut self, type_index: u32) -> Result<(), StackModelError> {
        let arity = self.arity(type_index)?;
        self.call_arity(arity, 1)
    }

    /// The table, once every function has been fed.
    pub fn finish(self) -> Result<FrameTable, StackModelError> {
        if self.open.is_some() {
            return Err(StackModelError::new(
                "function body without its final `end`",
            ));
        }
        if self.weights.len() != self.defined_functions.len() {
            return Err(StackModelError::new(
                "function section and code section differ in length",
            ));
        }
        Ok(FrameTable {
            weights: self.weights,
        })
    }

    fn function(&mut self) -> Result<&mut OpenFunction, StackModelError> {
        self.open
            .as_mut()
            .ok_or_else(|| StackModelError::new("operator outside of a function"))
    }

    fn open_block(&mut self, ty: BlockType, pops_condition: bool) -> Result<(), StackModelError> {
        let arity = self.block_arity(ty)?;
        let function = self.function()?;
        if function.reachable {
            if pops_condition {
                function.height = pop(function.height, 1)?;
            }
            let base = pop(function.height, arity.params)?;
            function.frames.push(Frame {
                base,
                params: arity.params,
                results: arity.results,
                entry_reachable: true,
            });
        } else {
            function.frames.push(Frame {
                base: 0,
                params: arity.params,
                results: arity.results,
                entry_reachable: false,
            });
        }
        Ok(())
    }

    fn call_arity(&mut self, arity: Arity, extra_pops: u32) -> Result<(), StackModelError> {
        let function = self.function()?;
        if function.reachable {
            function.height = pop(function.height, arity.params + extra_pops)? + arity.results;
            function.hmax = function.hmax.max(function.height);
        }
        Ok(())
    }

    fn finish_function(&mut self) {
        if let Some(function) = self.open.take() {
            let model = &self.model;
            let weight = model
                .frame_base
                .saturating_add(model.frame_per_param.saturating_mul(function.params as u64))
                .saturating_add(model.frame_per_local.saturating_mul(function.locals))
                .saturating_add(model.frame_per_value.saturating_mul(function.hmax as u64));
            self.weights.push(weight);
        }
    }

    fn arity(&self, type_index: u32) -> Result<Arity, StackModelError> {
        self.types
            .get(type_index as usize)
            .copied()
            .ok_or_else(|| StackModelError::new(format!("type index {type_index} out of range")))
    }

    /// The type of any function of the index space.
    fn function_arity(&self, function_index: u32) -> Result<Arity, StackModelError> {
        let index = function_index as usize;
        let type_index = match self.imported_functions.get(index) {
            Some(t) => *t,
            None => *self
                .defined_functions
                .get(index - self.imported_functions.len())
                .ok_or_else(|| {
                    StackModelError::new(format!("function index {function_index} out of range"))
                })?,
        };
        self.arity(type_index)
    }

    fn block_arity(&self, ty: BlockType) -> Result<Arity, StackModelError> {
        match ty {
            BlockType::Empty => Ok(Arity {
                params: 0,
                results: 0,
            }),
            BlockType::Value => Ok(Arity {
                params: 0,
                results: 1,
            }),
            BlockType::Function(type_index) => self.arity(type_index),
        }
    }
}

/// `height - count`, as an error instead of an underflow.
fn pop(height: u32, count: u32) -> Result<u32, StackModelError> {
    height
        .checked_sub(count)
        .ok_or_else(|| StackModelError::new("operand stack underflow"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A model with round numbers, so that expectations are easy to read: a weight is
    /// `1000 + 100 * params + 10 * locals + hmax`.
    const MODEL: StackModel = StackModel {
        frame_base: 1000,
        frame_per_param: 100,
        frame_per_local: 10,
        frame_per_value: 1,
        max_weight: 0,
        host_call_weight: 0,
    };

    fn weight(params: u64, locals: u64, hmax: u64) -> u64 {
        1000 + 100 * params + 10 * locals + hmax
    }

    /// One function of the given signature, fed by `body`, which must end with the final `end`.
    fn single(
        params: usize,
        results: usize,
        locals: u64,
        body: impl FnOnce(&mut FrameTableBuilder),
    ) -> u64 {
        let mut b = FrameTableBuilder::with_model(MODEL);
        b.add_type(params, results);
        b.add_defined_function(0);
        b.begin_function(locals).unwrap();
        body(&mut b);
        let table = b.finish().unwrap();
        assert_eq!(table.weights.len(), 1);
        table.weights[0]
    }

    #[test]
    fn empty_function() {
        assert_eq!(single(0, 0, 0, |b| b.end().unwrap()), weight(0, 0, 0));
    }

    #[test]
    fn params_and_locals_count() {
        assert_eq!(single(2, 0, 3, |b| b.end().unwrap()), weight(2, 3, 0));
    }

    #[test]
    fn fixed_effect_pops_then_pushes() {
        // 0 -> 1 -> 2 -> (pops 2, pushes 1) 1 -> 0
        let w = single(0, 0, 0, |b| {
            b.fixed(0, 1).unwrap();
            b.fixed(0, 1).unwrap();
            b.fixed(2, 1).unwrap();
            b.fixed(1, 0).unwrap();
            b.end().unwrap();
        });
        assert_eq!(w, weight(0, 0, 2));
    }

    #[test]
    fn the_result_of_the_function_stays_on_the_stack_at_the_end() {
        assert_eq!(
            single(0, 1, 0, |b| {
                b.fixed(0, 1).unwrap();
                b.end().unwrap();
            }),
            weight(0, 0, 1)
        );
    }

    #[test]
    fn a_block_pushes_its_results_when_it_ends() {
        // 1 value, then a block that gives one: 2 values live after its end, then one more
        let w = single(0, 0, 0, |b| {
            b.fixed(0, 1).unwrap();
            b.block(BlockType::Value).unwrap();
            b.fixed(0, 1).unwrap();
            b.end().unwrap();
            b.fixed(0, 1).unwrap();
            b.end().unwrap();
        });
        assert_eq!(w, weight(0, 0, 3));
    }

    #[test]
    fn if_pops_its_condition_and_else_restarts_the_branch() {
        // [a, cond] -> if pops cond -> then: 2 more values (3 live), else: 1 more (2 live)
        let w = single(0, 0, 0, |b| {
            b.fixed(0, 1).unwrap();
            b.fixed(0, 1).unwrap();
            b.if_(BlockType::Value).unwrap();
            b.fixed(0, 1).unwrap();
            b.fixed(0, 1).unwrap();
            b.fixed(2, 1).unwrap();
            b.else_().unwrap();
            b.fixed(0, 1).unwrap();
            b.end().unwrap();
            b.end().unwrap();
        });
        assert_eq!(w, weight(0, 0, 3));
    }

    #[test]
    fn code_after_a_branch_does_not_count() {
        let w = single(0, 0, 0, |b| {
            b.branch().unwrap();
            for _ in 0..10 {
                b.fixed(0, 1).unwrap();
            }
            b.end().unwrap();
        });
        assert_eq!(w, weight(0, 0, 0));
    }

    #[test]
    fn blocks_opened_in_unreachable_code_are_matched_and_ignored() {
        let w = single(0, 0, 0, |b| {
            b.branch().unwrap();
            b.block(BlockType::Empty).unwrap();
            b.loop_(BlockType::Empty).unwrap();
            b.if_(BlockType::Empty).unwrap();
            b.fixed(0, 5).unwrap();
            b.else_().unwrap();
            b.fixed(0, 5).unwrap();
            b.end().unwrap();
            b.end().unwrap();
            b.end().unwrap();
            b.end().unwrap();
        });
        assert_eq!(w, weight(0, 0, 0));
    }

    #[test]
    fn code_after_a_block_that_ended_unreachable_is_reachable_again() {
        // the inner block is unreachable inside, but the code after its end runs
        let w = single(0, 0, 0, |b| {
            b.block(BlockType::Empty).unwrap();
            b.block(BlockType::Empty).unwrap();
            b.branch().unwrap();
            b.fixed(0, 9).unwrap();
            b.end().unwrap();
            b.fixed(0, 3).unwrap();
            b.end().unwrap();
            b.end().unwrap();
        });
        assert_eq!(w, weight(0, 0, 3));
    }

    #[test]
    fn calls_pop_the_params_and_push_the_results() {
        let mut b = FrameTableBuilder::with_model(MODEL);
        b.add_type(3, 1); // type 0: (i32 i32 i32) -> i32
        b.add_type(0, 0); // type 1: () -> ()
        b.add_defined_function(0); // function 0
        b.add_defined_function(1); // function 1
        b.begin_function(0).unwrap();
        b.fixed(0, 1).unwrap();
        b.end().unwrap();
        b.begin_function(0).unwrap();
        b.fixed(0, 3).unwrap(); // three live values
        b.call(0).unwrap(); // pops 3, pushes 1
        b.fixed(1, 0).unwrap();
        b.end().unwrap();
        let t = b.finish().unwrap();
        assert_eq!(t.weights, vec![weight(3, 0, 1), weight(0, 0, 3)]);
    }

    #[test]
    fn imports_come_first_in_the_function_index_space() {
        let mut b = FrameTableBuilder::with_model(MODEL);
        b.add_type(2, 1);
        b.add_type(0, 0);
        b.add_imported_function(0); // function 0, the import
        b.add_defined_function(1); // function 1
        b.begin_function(0).unwrap();
        b.fixed(0, 2).unwrap();
        b.call(0).unwrap();
        b.fixed(1, 0).unwrap();
        b.end().unwrap();
        assert_eq!(b.finish().unwrap().weights, vec![weight(0, 0, 2)]);
    }

    #[test]
    fn call_indirect_also_pops_the_table_index() {
        let mut b = FrameTableBuilder::with_model(MODEL);
        b.add_type(1, 1);
        b.add_defined_function(0);
        b.begin_function(0).unwrap();
        b.fixed(0, 1).unwrap(); // the argument
        b.fixed(0, 1).unwrap(); // the table index
        b.call_indirect(0).unwrap();
        b.fixed(1, 0).unwrap();
        b.end().unwrap();
        // the function has one param, so params = 1
        assert_eq!(b.finish().unwrap().weights, vec![weight(1, 0, 2)]);
    }

    #[test]
    fn multi_value_blocks_take_params_and_give_results() {
        let mut b = FrameTableBuilder::with_model(MODEL);
        b.add_type(2, 1); // block type: takes 2, gives 1
        b.add_type(0, 0);
        b.add_defined_function(1);
        b.begin_function(0).unwrap();
        b.fixed(0, 4).unwrap(); // four live values
        b.block(BlockType::Function(0)).unwrap(); // the block owns the top two
        b.fixed(2, 1).unwrap();
        b.end().unwrap(); // after it: 2 + 1 = 3 live
        b.fixed(3, 0).unwrap();
        b.end().unwrap();
        assert_eq!(b.finish().unwrap().weights, vec![weight(0, 0, 4)]);
    }

    #[test]
    fn the_allowance_is_the_heaviest_function() {
        let mut b = FrameTableBuilder::with_model(MODEL);
        b.add_type(0, 0);
        b.add_type(1, 0);
        for t in [0, 0, 1] {
            b.add_defined_function(t);
        }
        for locals in [0, 3, 0] {
            b.begin_function(locals).unwrap();
            b.end().unwrap();
        }
        let t = b.finish().unwrap();
        assert_eq!(
            t.weights,
            vec![weight(0, 0, 0), weight(0, 3, 0), weight(1, 0, 0)]
        );
        assert_eq!(t.allowance(), weight(1, 0, 0));
    }

    #[test]
    fn disabled_version_has_no_builder() {
        assert!(FrameTableBuilder::new(StackModelVersion::Unconstrained).is_none());
        assert!(FrameTableBuilder::new(StackModelVersion::V1_0).is_some());
    }

    #[test]
    fn malformed_input_is_an_error_not_a_panic() {
        let new = || {
            let mut b = FrameTableBuilder::with_model(MODEL);
            b.add_type(0, 0);
            b.add_defined_function(0);
            b
        };
        // operator outside of a function
        assert!(new().fixed(0, 1).is_err());
        // more pops than values
        let mut b = new();
        b.begin_function(0).unwrap();
        assert!(b.fixed(1, 0).is_err());
        // call of a function that does not exist
        let mut b = new();
        b.begin_function(0).unwrap();
        assert!(b.call(7).is_err());
        // call_indirect of a type that does not exist
        let mut b = new();
        b.begin_function(0).unwrap();
        assert!(b.call_indirect(7).is_err());
        // body without a function
        let mut b = new();
        b.begin_function(0).unwrap();
        b.end().unwrap();
        assert!(b.begin_function(0).is_err());
        // a function that never ends
        let mut b = new();
        b.begin_function(0).unwrap();
        assert!(b.finish().is_err());
        // a function without a body
        assert!(new().finish().is_err());
        // an operator after the function ended
        let mut b = new();
        b.begin_function(0).unwrap();
        b.end().unwrap();
        assert!(b.end().is_err());
        // else outside of a block, begin inside a function
        let mut b = new();
        b.begin_function(0).unwrap();
        assert!(b.begin_function(0).is_err());
    }

    #[test]
    fn huge_counts_do_not_overflow() {
        let w = single(0, 0, u64::MAX, |b| b.end().unwrap());
        assert_eq!(w, u64::MAX);
    }
}
