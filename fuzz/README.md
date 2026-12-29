# Fuzz Testing

Fuzz targets for TokenSpot API-compatible Crypto Exchange MCP Server using cargo-fuzz (libFuzzer backend).

## Status & Open Items

The full historical analysis (`FUZZ_ANALYSIS.md`, 2026-07-02 → 2026-09-09, 18 tracked
items) was **closed and deleted on 2026-09-11** (the deletion predates the public
release's fresh git history — the original is not retained). Terse record (at analysis close): 10 targets;
every tracked item done except the two below; the program's first and only crash (UTF-8
char-boundary panic in the address maskers, 2026-09-09, 2,771 execs in) was **found and
fixed** with regression tests (`src/utils/address_masker.rs`), followed by a clean
278M-exec re-campaign; the rmcp 3.x migration item landed
in the same internal campaign (2026-09-11).

**Open items (the only two):**

1. **Conditional: post-2026-07-28 fuzz surfaces** *(unblocked — the stateless-core release
   landed 2026-09-11)*. Add targets for the new attacker-controllable strings adjacent
   to tool params, once they're actually exercised beyond the handshake:
   - **Server-minted handles** passed as tool arguments (SEP-2567) and **task handles**
     (`io.modelcontextprotocol/tasks` extension: `tasks/get|update|cancel`) — extend
     `tool_params.rs` or add a `handles.rs` target.
   - **MRTR `inputResponses`** — client-controlled retry payloads for destructive tools;
     natural fit alongside the guided confirm-before-execute prompts.
   - Per-request `_meta` (`protocolVersion`, capabilities, clientInfo) is parsed by
     rmcp, not this crate — no local target needed. Deprecated surfaces
     (Roots/Sampling/Logging) were never implemented here — nothing to remove.

2. **Deferred: structured fuzzing via `arbitrary`** (derive `Arbitrary`
   on param structs to generate semantically-valid inputs instead of random bytes).
   Low impact while plain serde deserialization is the boundary; its value rises once
   the handle/MRTR structs from item 1 exist — revisit then.

**Licensing note:** this crate is dev tooling with its **own lockfile** (production
graph: 205 crates; `scripts/analyze_licenses.{sh,ps1}` prints both graphs, production
first) and is never shipped — it is not part of the README's production license table. Its graph
includes `libfuzzer-sys` ((MIT OR Apache-2.0) AND **NCSA** — the permissive University
of Illinois/LLVM license of the fuzzer runtime itself); `cargo deny` does not gate this
crate. The fuzz lock is an **independent resolution**: patch-level drift from the main lock
(206 vs 205 production-graph crates when last measured) is expected and harmless — the fuzz suite
exercises this crate's own code, and security-relevant crates (e.g. `h2` 0.4.19) stay
aligned by the normal lock-refresh path.

## Targets

| Target | File | What It Tests |
|--------|------|---------------|
| `validators` | `fuzz_targets/validators.rs` | Input validation functions (all 11, incl. the completion-input MUST) |
| `prompt_args` | `fuzz_targets/prompt_args.rs` | Prompt argument parsing |
| `url_encode` | `fuzz_targets/url_encode.rs` | URL encoding safety (single + multi-param pairs) |
| `ws_parse` | `fuzz_targets/ws_parse.rs` | WebSocket message parser |
| `path_traversal` | `fuzz_targets/path_traversal.rs` | URI injection guard + hand-rolled percent decoder |
| `masking` | `fuzz_targets/masking.rs` | Address/code maskers (bounds-checked slicing) |
| `pii_masking` | `fuzz_targets/pii_masking.rs` | PII maskers — email/name/user-id/network-mask (docs-audited 2026-10-27 field set; boundary helpers shared with `masking`) |
| `tool_params` | `fuzz_targets/tool_params.rs` | All 28 tool parameter struct deserializations (params.rs + StreamListParams) |
| `ws_cache` | `fuzz_targets/ws_cache.rs` | WS cache capacity paths (drop-at-capacity + eviction) |
| `stream_name` | `fuzz_targets/stream_name.rs` | WS stream-name validator → URL builder pair |
| `response_deser` | `fuzz_targets/response_deser.rs` | The upstream-response deserialization boundary (server→client twin of `tool_params`): every API response struct through the lenient drift-absorbing visitors |

## Running

```bash
# Install nightly toolchain (required for sanitizers)
rustup install nightly

# Install cargo-fuzz
cargo install cargo-fuzz

# Run a target (Ctrl-C to stop)
cargo +nightly fuzz run validators

# Run with sanitizers disabled (faster for safe Rust)
cargo +nightly fuzz run --sanitizer none validators

# Run for N seconds
cargo +nightly fuzz run validators -- -max_total_time=300

# Run with a dictionary (strongly recommended for the JSON-boundary targets:
# tool_params, prompt_args, ws_parse, ws_cache, response_deser — domain
# tokens guide mutation past serde's structural reject paths). NOTE: -dict
# paths resolve against the INVOKING directory — from the repo root as shown,
# or drop the fuzz/ prefix when invoking from inside fuzz/ (-dict=dicts/…).
cargo +nightly fuzz run tool_params -- -dict=fuzz/dicts/tokenspot.dict

# ws_parse only: the 64 KB oversize guard sits above libFuzzer's default
# max_len (4096) — raise it when that arm matters (it is unit-pinned by
# oversized_message_is_safe otherwise)
cargo +nightly fuzz run ws_parse -- -max_len=70000

# Re-run a crash
cargo +nightly fuzz run validators fuzz/artifacts/validators/crash-<hash>

# Coverage analysis
cargo +nightly fuzz coverage validators
```

## Platform Note

Campaign *runs* require Linux (WSL or CI). On Windows/MSVC the targets build with the
default AddressSanitizer, but `--sanitizer none` fails to link (MSVC lacks ELF-style
`__sancov_pcs` section symbols) and the ASan binaries need
`clang_rt.asan_dynamic-x86_64.dll` on `PATH`.

## Campaign History

| Date | Target | Duration | Iterations | Crashes | Notes |
|------|--------|----------|------------|---------|-------|
| 2026-06-06 | `url_encode` | 31s | 1,929,241 | 0 | Linux, nightly, sanitizer=address |
| 2026-06-06 | `validators` | 31s | 1,313,900 | 0 | Linux, nightly, sanitizer=none |
| 2026-06-06 | `prompt_args` | 33s | 294,740 | 0 | Linux, nightly, sanitizer=none |
| 2026-06-06 | `ws_parse` | 31s | 16,950 | 0 | Linux, nightly, sanitizer=none |
| 2026-09-09 | `stream_name` | 300s | 166,777,512 | 0 | WSL2, nightly, sanitizer=none — fastest |
| 2026-09-09 | `validators` | 300s | 11,943,411 | 0 | WSL2, nightly, sanitizer=none — all 10 validators |
| 2026-09-09 | `path_traversal` | 300s | 73,820,808 | 0 | WSL2, nightly, sanitizer=none |
| 2026-09-09 | `masking` | n/a (crash) | 2,771 | **1** | WSL2 — **CRASH: UTF-8 char-boundary panic (fixed same day, regression tests in `src/utils/address_masker.rs`)** |
| 2026-09-09 | `masking` (post-fix) | 300s | 278,410,796 | 0 | WSL2, nightly, sanitizer=none — post-fix: 925k exec/s, zero crashes |
| 2026-09-09 | `tool_params` | 300s | 1,722,143 | 0 | WSL2, nightly, sanitizer=none — 28 structs |
| 2026-09-09 | `ws_cache` | 300s | 114,548 | 0 | WSL2, nightly, sanitizer=none — slowest (pre-fill + parse) |
| 2026-09-12 | `validators` | 61s | 1,543,805 | 0 | WSL2, sanitizer=none — pre-push smoke; first run vs opaque-id types |
| 2026-09-12 | `masking` | 61s | 59,760,464 | 0 | WSL2, sanitizer=none — pre-push smoke |
| 2026-09-12 | `prompt_args` | 62s | 428,415 | 0 | WSL2, sanitizer=none — pre-push smoke |
| 2026-09-12 | `tool_params` | 65s | 282,972 | 0 | WSL2, sanitizer=none — pre-push smoke; 27 structs incl. lenient `Order` fields |
| 2026-09-12 | `ws_cache` | 61s | 89,205 | 0 | WSL2, sanitizer=none — pre-push smoke |
| 2026-09-24 | `validators` | 301s | 11,839,051 | 0 | WSL2, sanitizer=none — all 11 incl. the new completion-input leg (NUL-split pair); libFuzzer's exit recommended-dictionary suggestions were dominated by NUL-prefixed byte strings from that split — not promoted |
| 2026-09-24 | `response_deser` | 304s | 1,282,407 | 0 | WSL2, sanitizer=none, `-dict=dicts/tokenspot.dict` (invoked from `fuzz/`) — first campaign of the new target: 24 response legs incl. the drift shapes, zero panics; recommended-dict output was little-endian integer byte noise from the number visitors — not promoted |

## Regimen

- Run each target for ≥ 5 minutes before releases
- Run overnight before major version bumps
- Keep seed corpus in `fuzz/corpus/<target>/`

## Sanitizer Strategy

- **AddressSanitizer (`--sanitizer address`):** Use for targets with raw pointer access,
  unsafe code, or complex memory management. Slower (~2x overhead) but catches memory bugs
  (use-after-free, buffer overflows). Use as default when unsure.
- **None (`--sanitizer none`):** Use for safe-Rust-only targets (validators, serde
  deserialization, masking). Much faster — 2x+ throughput improvement — and catches logic
  bugs and panics. TokenSpot's fuzz targets are overwhelmingly safe Rust, so `none` is
  the recommended default here.
- **MemorySanitizer (`--sanitizer memory`):** Use to detect uninitialized memory reads.
  Rarely needed for safe Rust (the compiler prevents it), but useful when fuzzing FFI or
  unsafe code paths.

**Choosing for TokenSpot targets:**

| Target | Recommended | Why |
|--------|-------------|-----|
| `validators`, `prompt_args`, `tool_params`, `masking` | `none` | Pure safe Rust (serde, string ops) |
| `url_encode` | `none` | Delegates to `serde_urlencoded` crate |
| `path_traversal` | `none` | Hand-rolled decoder, but safe Rust byte iteration |
| `ws_parse`, `ws_cache` | `none` | Safe Rust + tokio; async overhead dominates, so `none` maximizes iterations |

The 2026-06-06 campaign used `address` for `url_encode` for baseline comparison; subsequent
campaigns use `none` for consistency and throughput.
