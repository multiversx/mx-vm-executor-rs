//! The tests every executor backend must pass, and the generator that keeps each backend's
//! copy of them complete.
//!
//! # How it fits together
//!
//! The suite, in [`suite`], is written against
//! [`ExecutorFactory`](multiversx_chain_vm_executor::ExecutorFactory), so nothing in it names a
//! backend. Each test is a `pub fn(&dyn ExecutorFactory)` marked `#[conformance_test]`.
//!
//! The backends are listed in `src/backends.rs`: where each crate is, its factory type, and
//! the suite tests it is allowed to skip. From the suite and that list, this crate generates
//! one file per backend, `tests/conformance.rs`, with one `#[test]` per suite function.
//!
//! This crate's own test, `backends_up_to_date`, regenerates those files and compares. When
//! one differs it is rewritten and the test fails, so a stale file never passes `cargo test`.
//! Adding a test to the suite therefore needs nothing else: the next `cargo test` adds it to
//! every backend.
//!
//! The backends are tested in separate binaries. That matters: the two Wasmer versions export
//! the same `wasmer_vm_*` helper symbols, and a process linking both calls into the wrong one.
//!
//! # What belongs here
//!
//! The behaviour the *host* depends on and must not have to think about: that a call reports
//! the same outcome, that gas is counted, that a reset really resets, that an artifact
//! round-trips. Anything true of one backend in particular stays in that backend's own tests.
//! If an assertion here fails on one backend and passes on the other, a host written against
//! the trait set has been told a lie, and that is worth a failing test regardless of which
//! backend is "right".
//!
//! # Adding a backend
//!
//! Add this crate to the backend as a path-only dev-dependency, add an entry to
//! `src/backends.rs`, and run `cargo test -p multiversx-chain-vm-executor-conformance`.

#[cfg(test)]
mod backends;
#[cfg(test)]
mod generate;
mod harness;
pub mod suite;
