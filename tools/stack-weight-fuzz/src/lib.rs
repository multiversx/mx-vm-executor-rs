//! Fuzz for the wasm frame weight model (see `projects/executor/PLAN-stack-tracking.md`).
//!
//! 1. [`generator`] builds a self-recursive function with a known shape (params, locals, operand
//!    stack height) and says what the model sees of it ([`generator::Features`]).
//! 2. [`engine::measure`] recurses it on threads of two stack sizes and derives the real native
//!    bytes per level.
//! 3. [`model::Model`] must never give less than that.
//!
//! The same cases are meant to run on every engine we may use, Wasmer 7 included: only
//! [`engine::Engine`] changes.

pub mod engine;
pub mod generator;
pub mod model;
pub mod rng;

#[cfg(feature = "wasmer2")]
#[allow(dead_code, unused_variables)]
mod callback_hooks;
#[cfg(feature = "wasmer2")]
pub mod engine_wasmer2;
