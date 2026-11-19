/// The constants of a stack model version. The weight of a function `F` is
///
/// ```text
/// frame_base + frame_per_param * params(F) + frame_per_local * locals(F)
///            + frame_per_value * hmax(F)
/// ```
///
/// where `hmax(F)` is the highest operand-stack height of `F` in reachable code.
///
/// The constants of every version are generated from the Go VM's `wasm_stack_model_v*.txt`: a
/// change to any of them is a new version, never an edit of a released one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StackModel {
    /// Weight of a function with no params, locals or operand values.
    pub frame_base: u64,
    pub frame_per_param: u64,
    pub frame_per_local: u64,
    /// Per operand-stack value, at the highest point of the function.
    pub frame_per_value: u64,
    /// Budget of live frame weight for one instance.
    pub max_weight: u64,
    /// Added at every call of an imported function.
    pub host_call_weight: u64,
}

/// How an operator changes the operand stack.
///
/// The effect carries no operands: an engine maps each of its operators to an effect (generated
/// table), and passes what the effect needs (a block type, a function index) to the
/// [`FrameTableBuilder`](crate::FrameTableBuilder) method of the same name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StackEffect {
    /// Pops, then pushes, a fixed number of values.
    Fixed {
        pops: u32,
        pushes: u32,
    },
    Block,
    Loop,
    If,
    Else,
    End,
    /// Ends the reachable part of the block (`br`, `br_table`, `return`, `unreachable`).
    Branch,
    Call,
    CallIndirect,
}
