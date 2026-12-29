//! Shared test infrastructure for the mock-upstream suites
//! . A `mod.rs` in a subdirectory is NOT a test
//! target — only top-level `tests/*.rs` files compile as suites — so this
//! module is pure shared library code for them.

pub mod fixtures;
pub mod mock_upstream;
