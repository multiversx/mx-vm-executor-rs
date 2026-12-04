//! The frame weight model under test: the native stack bytes that one recursion level of a
//! function is assumed to take. This is the candidate for the consensus rule; the fuzz checks that
//! it is never below what the engine really uses.

use crate::generator::{Case, Features};

#[derive(Clone, Copy, Debug)]
pub struct Model {
    pub base: u64,
    pub per_param: u64,
    pub per_local: u64,
    /// Per operand value in the maximum height of the function.
    pub per_value: u64,
}

impl Model {
    /// The constants of the first measurements (arm64). A param costs 12 bytes in its own
    /// function's frame; the 27 of the first plan also included the pushed argument, which the
    /// operand height at the call already counts.
    pub const PLAN: Model = Model {
        base: 80,
        per_param: 16,
        per_local: 8,
        per_value: 16,
    };

    pub fn weight(&self, f: &Features) -> u64 {
        self.base
            + self.per_param * f.params as u64
            + self.per_local * f.locals as u64
            + self.per_value * f.max_height as u64
    }

    /// Bytes per recursion level of a case: the weight of its function, or for a mutual
    /// recursion the average of the two (one round trip is two levels).
    pub fn case_weight(&self, case: &Case) -> f64 {
        let all = case.all_features();
        all.iter().map(|f| self.weight(f)).sum::<u64>() as f64 / all.len() as f64
    }
}
