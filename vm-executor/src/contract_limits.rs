//! Limits on what a smart contract may declare.
//!
//! They are protocol rules, the same for every executor implementation; each executor enforces
//! them in its own way.

/// The largest memory, in WebAssembly pages (64 KiB), that a contract may declare: its maximum,
/// or its minimum when it declares no maximum.
pub const MAX_MEMORY_PAGES: u32 = 20;

/// The largest maximum size, in elements, that a table may declare (the Go VM's
/// `maxAllowedTableElements`).
pub const MAX_TABLE_ELEMENTS: u32 = 10_000;
