/// Selects the stack model: the rule that estimates how much native stack each wasm function
/// uses, and the budget that a contract may spend (see `InstanceConfig`).
///
/// The model itself (the stack effect of every opcode, the frame weight constants and the budget)
/// is generated code, one set per version, so that every node uses the same one: only the version
/// is configured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StackModelVersion {
    /// No stack tracking: wasm calls are limited only by the native thread stack.
    Unconstrained,

    /// The first model, measured on Singlepass (arm64 and x86_64).
    V1_0,
}

impl StackModelVersion {
    /// Converts a numeric stack model version identifier into a `StackModelVersion`.
    ///
    /// * `0` maps to [`StackModelVersion::Unconstrained`].
    /// * `1` maps to [`StackModelVersion::V1_0`].
    ///
    /// Any other value returns `None`. This is used when decoding the version received over the
    /// C API.
    pub fn from_u32(value: u32) -> Option<Self> {
        match value {
            0 => Some(StackModelVersion::Unconstrained),
            1 => Some(StackModelVersion::V1_0),
            _ => None,
        }
    }

    /// The numeric identifier of the version, the inverse of [`StackModelVersion::from_u32`].
    pub fn to_u32(self) -> u32 {
        match self {
            StackModelVersion::Unconstrained => 0,
            StackModelVersion::V1_0 => 1,
        }
    }
}
