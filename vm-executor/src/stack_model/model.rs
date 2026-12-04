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
    /// Budget of live frame weight for one instance.
    pub max_weight: u64,
    /// What a single function may be: a module with a function over a limit is refused.
    pub limits: FunctionLimits,
    /// Weight of a function with no params, locals or operand values.
    pub frame_base: u64,
    pub frame_per_param: u64,
    pub frame_per_local: u64,
    /// Per operand-stack value, at the highest point of the function.
    pub frame_per_value: u64,
}

/// The limits on a single function, checked by the [`FrameTableBuilder`](crate::FrameTableBuilder)
/// as the function is fed: a module with a function over any of them is refused before it is
/// compiled. They are consensus rules, part of the stack model version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FunctionLimits {
    /// The largest frame weight of a function. At most `max_weight`, so that every frame that can
    /// run, the entry function included, is inside the budget.
    pub max_frame_weight: u64,
    /// The most blocks (`block`, `loop`, `if`) open at once inside a function body, the body itself
    /// not counted, blocks in unreachable code counted.
    pub max_control_depth: u64,
    /// The most state held in the open blocks at once: the sum, over the reachable blocks open at a
    /// point, of params + locals + operand height before the block operator. Singlepass keeps a
    /// copy of its machine state (locals and operand values) for every open block, so this bounds
    /// the memory of compiling the function.
    pub max_open_block_state: u64,
}

impl FunctionLimits {
    /// No limit at all: for models that only measure (tools and tests).
    pub const NONE: FunctionLimits = FunctionLimits {
        max_frame_weight: u64::MAX,
        max_control_depth: u64::MAX,
        max_open_block_state: u64::MAX,
    };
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
