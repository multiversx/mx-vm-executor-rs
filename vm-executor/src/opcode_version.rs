/// Specifies which set of opcodes is allowed by the VM.
///
/// Opcodes outside the selected set are rejected when a contract is compiled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpcodeVersion {
    /// The original opcode set.
    V1_0,

    /// `V1_0` without the following opcodes, which no contract built with the
    /// current SDK toolchain can emit:
    ///
    /// * legacy exception handling: `Catch`, `CatchAll`, `Delegate`,
    ///   `Rethrow`, `Throw`, `Try`, `Unwind`
    /// * reference types: `RefFunc`, `RefIsNull`, `RefNull`, `TypedSelect`
    /// * tail calls: `ReturnCall`, `ReturnCallIndirect`
    ///
    /// It adds no new opcodes.
    V1_1,
}

impl OpcodeVersion {
    /// Converts a numeric opcode version identifier into an `OpcodeVersion`.
    ///
    /// * `0` maps to [`OpcodeVersion::V1_0`].
    /// * `1` maps to [`OpcodeVersion::V1_1`].
    ///
    /// Any other value returns `None`. This is used when decoding the opcode
    /// version received over the C API.
    pub fn from_u32(value: u32) -> Option<Self> {
        match value {
            0 => Some(OpcodeVersion::V1_0),
            1 => Some(OpcodeVersion::V1_1),
            _ => None,
        }
    }

    /// The numeric identifier of the version, the inverse of [`OpcodeVersion::from_u32`].
    pub fn to_u32(self) -> u32 {
        match self {
            OpcodeVersion::V1_0 => 0,
            OpcodeVersion::V1_1 => 1,
        }
    }
}
