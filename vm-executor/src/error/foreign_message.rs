use std::fmt::{self, Display, Formatter};

/// Text that comes from a dependency (Wasmer, wasmparser, wat), or from the contract itself, and
/// not from this crate.
///
/// Kept apart so that the open errors are visible in the types: a variant without a
/// `ForeignMessage` has text fully defined here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForeignMessage(pub String);

impl ForeignMessage {
    pub fn new(message: impl Display) -> Self {
        ForeignMessage(message.to_string())
    }
}

impl Display for ForeignMessage {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}
