//! The suite. Every `#[conformance_test]` function in these modules becomes one generated test
//! in each backend, in a module of the same name.
//!
//! A new module must be declared here, as `pub mod`, and live in its own file in this
//! directory: the generator reads the files, the compiler reads this list, and the generated
//! code only compiles when the two agree.

pub mod caching;
pub mod creation;
pub mod gas;
pub mod memory;
pub mod reset;
pub mod stop;
