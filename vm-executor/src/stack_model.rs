//! The stack model: an estimate of the native stack that each wasm function uses, and the budget
//! that a contract may spend. It is a consensus rule: it depends on the wasm module and on the
//! [`StackModelVersion`], and on nothing else, so every node computes the same numbers, whatever
//! engine it runs.
//!
//! Nothing in this module depends on an engine or on a wasm parser:
//!
//! * [`StackModel`]: the constants of a version (generated, see `model_versions.rs`), with the
//!   [`FunctionLimits`] that every function of a module must keep to.
//! * [`StackEffect`]: how an operator changes the operand stack. The table from operators to
//!   effects is generated too, but it is keyed by the engine's operator type, so it lives with the
//!   engine.
//! * [`FrameTableBuilder`]: the algorithm. The engine feeds it the types, the functions and the
//!   operators of a module, in order, and gets a [`FrameTable`]: the weight of every function.
//!
//! See `projects/executor/PLAN-stack-tracking.md`.

mod frame_table;
mod frame_table_builder;
mod model;
mod model_versions;
mod version;

pub use frame_table::{FrameTable, ModuleStackModel};
pub use frame_table_builder::{BlockType, FrameTableBuilder, FunctionLimit, StackModelError};
pub use model::{FunctionLimits, StackEffect, StackModel};
pub use version::StackModelVersion;
