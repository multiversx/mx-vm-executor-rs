use std::fmt::{self, Display, Formatter};

/// Text that comes from a dependency (Wasmer, wasmparser), from the host, or from the contract
/// itself, and not from this crate.
///
/// Only ever part of the details of a long message, never of a short message: kept apart so
/// that this is visible in the types.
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
