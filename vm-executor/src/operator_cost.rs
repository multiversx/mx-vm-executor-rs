/// What executing one WASM operator costs.
///
/// Not to be confused with [`crate::OperatorCostTable`], the costs of all operators, as
/// configured by the gas schedule. This is the cost of one occurrence of one operator, looked up
/// in that table by the backends' metering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperatorCost {
    /// The operator is not allowed by the configured opcode version, so it has no cost.
    ///
    /// Modules that contain it are rejected at compile time.
    Illegal,

    /// The operator is charged once, no matter what its operands are.
    Base(u32),
}
