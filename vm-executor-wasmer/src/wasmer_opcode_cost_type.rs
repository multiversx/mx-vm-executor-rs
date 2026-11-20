/// What executing one WASM operator costs.
///
/// Not to be confused with `ExecutorGasSchedule`, which is the full cost table, as configured by the
/// gas schedule. This is the cost of one occurrence of one operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cost {
    /// The operator is not allowed by the configured opcode version, so it has no cost.
    ///
    /// Modules that contain it are rejected at compile time.
    Illegal,

    /// The operator is charged once, no matter what its operands are.
    Base(u32),
}
