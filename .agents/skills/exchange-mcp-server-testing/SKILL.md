---
name: exchange-mcp-server-testing
description: "Testing patterns and requirements for the exchange MCP server repository. Use when writing tests, fixtures, or fuzz targets. Keywords: testing, mock upstream, wire test, fuzz, coverage, proptest, fixtures, e2e, process test, stderr allowlist, gate checklist, counts, roster pin"
license: Apache-2.0
metadata:
  last-reviewed: 2026-12-29
---

# Exchange MCP Server — Testing Patterns

## Test infrastructure — what to use

- Drive HTTP-facing tests through the **mock upstream** (`tests/common/mock_upstream.rs`): recorder → scripted sequence → per-path override → fixture router; `Drop` aborts the accept loop.
- Shape fixtures (`tests/common/fixtures.rs`) from the README drift table — change fixtures and drift table in the same PR.
- Use the **wire-test harness** (`bootstrap/transport.rs` tests) for Origin/Host/bearer guard tests: ephemeral listener + hyper `serve_connection` + reqwest probes. Transport tests are `#[cfg(all(test, feature = "transport-http"))]` — CI's `--all-features` exercises them.
- Treat `tests/common/`'s `#[allow(dead_code)]` annotations as permanent policy — the module compiles into every test binary independently, so a harness method used by one suite legitimately warns in the others.
- Prove process wiring with the **process-level e2e** (`tests/process_stdio_tests.rs`): spawn the real binary, drive JSON-RPC over stdio, assert protocol behavior AND the **banner-only stderr allowlist** (any leaked emitter fails — never enumerate forbidden patterns); keep the default filter strings contract-pinned.
- Get genuine `reqwest::Error`s for `Http`-variant paths from loopback port 1 (`127.0.0.1:1` — instant refuse, every platform, no mock) — precedents: `from_http_maps_http_error_with_connect_flag`, `exhausted_retries_annotate_http_transport_terminal_error`.

## Naming conventions

- Name tests for behavior: `burn_guard_lifts_only_with_operator_override`, never `test_burn_1`.
- Aim for one assertion per test; put custom messages on every `assert!`/`assert_eq!`.
- Comment the contract being pinned, not the mechanics.

## Ship every new tool with

1. **Unit tests** in the tool's `#[cfg(test)] mod tests` — validation-rejection proofs (chain, currency, amount).
2. A **mock-upstream test** — happy path + in-band error path (`inband_400!` pattern in `inband_error_tests.rs`).
3. For destructive tools: hit-count proof (`request_count == 0` on rejection), exact-form-body assertion, retry-behavior proof (with/without idempotency key).
4. **Router registration** — an integration test asserting the tool appears in `tools/list`.
5. **The moved counts** — update `lists_all_expected_tools`'s exact roster pin (`== 40`) and the README/CONTRIBUTING test counts in the same commit; `>=` floors drift silently.

## Coverage floor

- Stay above the CI-enforced **90% line floor** (`cargo llvm-cov --fail-under-lines 90`); run `cargo llvm-cov --all-features` locally for the summary table.
- Investigate when the margin drops below 1.5 pt — print the per-file table, take the top uncovered file, and add tests before the next production change.
- Keep coverage figures in docs current-and-dateless (bump with every gate re-measure, no timestamps — CONTRIBUTING → Documentation & decision records); treat CI as the live authority between updates.
- Accept the honestly-uncovered files (signals.rs, run_http env body) — never contort the design for coverage.

## Env-var testing rules

- **NEVER toggle env vars in parallel tests** — the OnceLock caches make it a race. Instead use:
  - `_test_set_*_enabled()` override helpers (AtomicBool behind `#[cfg(test)]`).
  - The **shared global test lock** (`MASKING_TEST_LOCK` pattern) when a test must set a real env flag — a module-local `Mutex` alone lost a cross-module race under llvm-cov (the 2026-11-03 flake). Guard async tests with `#[expect(await_holding_lock)]` + written reason.
  - For env vars read once at startup (WS URL): ONE whole-lifecycle test with `SAFETY(env)` justification for the edition-2024 `unsafe` set_var.
- Never toggle env in integration tests — they share the OnceLock cache.

## Fuzzing

- Keep the 11 cargo-fuzz targets green (see `fuzz/README.md`); the weekly `fuzz.yml` smoke runs 10 — `response_deser` is dict-dependent, run it from `fuzz/` with `--dict=dicts/tokenspot.dict` (the fuzz dictionary, named for the dialect).
- Add a fuzz target for every new validator/masker/parser; assert no-panic in every `fuzz_target!`.
- Choose sanitizers deliberately: `--sanitizer none` for safe-Rust-only targets (2× throughput), `--sanitizer address` for unsafe/FFI targets.

## Proptest

- Add a never-panic property to `proptest_tests.rs` when a new validator ships: `proptest! { #[test] fn validate_X_never_panics(s in ".*") }`.

## Gate checklist — run before every commit

```bash
cargo clippy --all-features --all-targets -- -D warnings
cargo test --all-features
cargo fmt --check  # or just cargo fmt
```

Update the moved counts after test additions — tests, the `== 40` roster pin, param-struct count — in README and CONTRIBUTING in the same commit (dateless and current; CONTRIBUTING → Documentation & decision records).

## What NOT to do

- **Never assert on live API responses** — go through the mock upstream or a seeded WS cache.
- **Never use `#[should_panic]`** when `Result::is_err()` works.
- **Never use `sleep()` for synchronization** — use channels, watch, or timeout-wrapped status polling.
- **Never skip the in-band error arm** — give every tool family at least one `isError: true` probe.
- **Never add a test that duplicates a test-pinned contract** — when the shape is already byte-exact-pinned (maskers, HMAC vectors, wire codes), extend the existing test.

## Pairs with

- `exchange-mcp-server-conventions` — the code rules the ship-with checklist enforces.
- `exchange-mcp-server-upstream-drift` — shape fixtures from the drift table; its fixture/drift-row co-maintenance rule is canonical there.