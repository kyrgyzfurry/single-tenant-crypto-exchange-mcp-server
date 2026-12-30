# Contributing to TokenSpot API-compatible Crypto Exchange MCP Server

This file carries everything a contributor needs; the [README](README.md) stays operator/user-facing (setup, tools, API drift, error model, security disclosures).

## Build

```bash
# Debug
cargo build

# Release. NOTE: the default build is stdio-only — add --all-features if you
# plan to use TRANSPORT=http (the HTTP transport is feature-gated).
cargo build --release --all-features
```

### Toolchains — pinned and deliberate

The development toolchain is pinned in `rust-toolchain.toml` (read it for the current version; components `rustfmt`, `clippy`, `rust-docs`, `llvm-tools-preview`). Inside this checkout rustup auto-installs it and selects it for bare `cargo` — so **WSL, Windows, and CI all resolve the byte-identical toolchain**. That structurally closes the version-skew class of the traps below: clippy is unstable under `-D warnings` across toolchain versions *by design* (new lints ship every release), so an unpinned toolchain can let gates pass on one side and fail on the other.

Precedence (rustup): an explicit `+toolchain` (fuzzing: `cargo +nightly fuzz run …`) beats the `RUSTUP_TOOLCHAIN` env var, which beats the file, which beats your rustup default. The MSRV workflow sets `RUSTUP_TOOLCHAIN` per matrix leg — 1.89 stays honestly enforced, and its `stable` leg is the repo's true latest-stable canary.

**First run / editor note:** the auto-install fires on the first *cargo/rustc* invocation, so a fresh clone (or a pin bump) can leave the toolchain absent for a moment — if rust-analyzer reports `toolchain '1.96-…' is not installed`, run any cargo command once (the install persists) and restart the RA server (`rust-analyzer: Restart Server`) — it caches workspace-load failures from before the toolchain existed (verified 2026-09-23: both of RA's failing probes succeeded through the same shims once the toolchain was on disk; only the cached workspace load needed the restart).

**Promoting a new Rust** is deliberate, like a dependency bump. `rust-toolchain.latest.toml` is the probe — inert by name (rustup reads only `rust-toolchain`/`rust-toolchain.toml`), carrying the moving `stable` channel with the same components:

```bash
# STEP 0 — rustup never auto-updates an installed channel. Without this, the
# probe below resolves your months-old installed "stable" and "promotes" to a
# compiler you may already have passed (observed 2026-10-26: a stale 1.96.0).
rustup update stable
cp rust-toolchain.latest.toml rust-toolchain.toml
cargo test --all-features && cargo clippy --all-features -- -D warnings && cargo fmt --check
# green -> pin the new exact version in rust-toolchain.toml and update the README "verified on" note
# red   -> git checkout -- rust-toolchain.toml
```

**Contributor's working set:** the pin auto-installs on the first `cargo` invocation — that's all a build/test contributor needs. `+nightly` is required only for fuzzing; `+1.89` only to run the msrv workflow's leg locally (`cargo +1.89 check --all-features --locked` — CI enforces it regardless). Retire old toolchains after a promotion (`rustup toolchain uninstall <old>`); the pin's minor-tracking style (`1.99`) bounds drift to the patch line — patches arrive via `rustup update`, deliberately.

**Toolchain operator traps** (all observed live, 2026-10-26, during the 1.96→1.99 promotion):

- **A channel pin and an installed channel are not the same thing.** Switching the pin from `1.96` to `stable` made `rustc --version` report *1.96.0* — the installed `stable` directory, last synced months earlier — even though the `1.96` pin had been resolving to 1.96.1 all along. Symptom to recognize: a version going **backwards** after editing the pin. Fix: `rustup update stable` (now step 0 of the ritual).
- **Prefer `+toolchain` over the env var.** On cmd, `set RUSTUP_TOOLCHAIN=1.89 && cargo …` bakes the trailing space into the value → `override toolchain '1.89 ' is not installed`. Quote it if you must (`set "RUSTUP_TOOLCHAIN=1.89"`), but `cargo +1.89 …` is the form that cannot go wrong.
- **Interrupted installs leave broken toolchains** — `missing manifest in toolchain …` from a killed auto-install, or component-rename failures (`os error 145: The directory is not empty`) on repair. Fix in order: `rustup toolchain install <tc> --force`; add `--profile minimal` if rust-docs conflicts again; stubborn cases, uninstall + delete the leftover `~/.rustup/toolchains/<tc>` directory + reinstall.
- **Channel names are directories, not aliases.** `stable` and `1.99` are two separate rustup installs even at one identical version — compare the `(hash date)` in `rustc --version` to prove identity. A pin change that only changes the *name* re-triggers auto-install (~1 min) and a full world rebuild under the new directory, with a byte-identical compiler: re-running the full gates after such a switch proves nothing — the rebuild is the only difference. Budget the rebuild for the next natural cargo invocation instead.

> **Dual-toolchain heads-up:** `target/release/` can hold both a Linux binary
> (built from WSL) and a Windows `.exe` (built from cmd/PowerShell). Build with
> the toolchain your MCP client actually launches — a Windows MCP client will
> keep serving a stale `.exe` while you rebuild the ELF in WSL (observed
> 2026-09-11: a "rebuilt and restarted" server was still the hours-old exe).
> Related: Windows-side rust-analyzer can race WSL-side `cargo update` writes
> and revert `Cargo.lock` (last-writer-wins) — commit lock changes immediately
> after updating (observed 2026-09-11). Also related: the coverage dir isn't
> cross-platform either — mixed ELF/MSVC artifacts in `target/llvm-cov-target/`
> break the other side's llvm-cov; see *Coverage* below (observed 2026-09-17).

## Gates — every PR must keep these green

```bash
cargo test --all-features                 # 675 pass + 4 ignored = 679 total (kept current, no dates)
cargo clippy --all-features -- -D warnings
cargo fmt --check
```

(`rustfmt.toml`: `max_width = 120`; `edition` + an explicit `style_edition` aligned to
the crate's 2024 — explicit because standalone rustfmt (IDE plugins, scripts) defaults
to 2015 style while `cargo fmt` infers 2024, the inconsistency the official docs warn
about; `newline_style = "Unix"` enforces the LF rule at the formatter level — the
working-copy twin of the `.gitattributes` rule. Nightly-only options —
`imports_granularity`, `group_imports`, `wrap_comments` — are deliberately absent: the
fmt gate runs the pinned stable toolchain, and a second formatting source is exactly
the drift the pin exists to prevent.)

Two criterion benches live in `benches/` (`hmac_bench`, `ws_cache_bench` — signing
throughput and the WS cache read path; `harness = false` in `Cargo.toml`). They are
**not** part of the gate set: run `cargo bench` on demand when touching the HMAC
hot path or `WsState` locking.

CI additionally enforces the coverage floor below and runs the fuzz smoke on a weekly schedule.

### Coverage — cargo-llvm-cov (the 90% line floor)

CI runs `cargo llvm-cov --all-features --lcov --output-path lcov.info --fail-under-lines 90`
(`ci.yml`) and uploads the LCOV to Codecov (best-effort). Run it locally before pushing
coverage-affecting changes:

```bash
# One-time setup
cargo install cargo-llvm-cov
rustup component add llvm-tools-preview
# (cargo-llvm-cov itself offers to install the component on first run — answer Y; it is
#  a toolchain-side component only: nothing enters Cargo.toml or the license table.)

# Local summary — the per-file table, no artifacts
cargo llvm-cov --all-features

# Exactly what CI runs
cargo llvm-cov --all-features --lcov --output-path lcov.info --fail-under-lines 90

# Browsable HTML report → target/llvm-cov/html/index.html
cargo llvm-cov --all-features --html
```

- **First local run compiles the whole tree with instrumentation** — several minutes;
  subsequent runs are incremental.
- Runs set `cfg(coverage)` (opt out with `--no-cfg-coverage` if it interferes).
- **The coverage target dir is not cross-platform** (observed 2026-09-17): instrumenting
  from both Windows and WSL into the shared `target/llvm-cov-target/` leaves mixed
  ELF/MSVC artifacts, and the other side's `llvm-cov` then fails with
  `…single_tenant_crypto_exchange_mcp_server.pdb: The file was not recognized as a valid object file`
  (a Windows-side run's `.pdb/.lib/.exp/.exe` pollute the Linux run's object list, and
  vice versa). Pick one side for coverage runs, or `rm -rf target/llvm-cov-target`
  before switching sides.
- **Honestly-uncovered by design:** the `signals.rs` Ctrl+C await interior (~5 lines —
  needs real signal delivery to a child; its *spawn* IS covered by the process tests)
  and `logging.rs`'s dotenv-error `eprintln` (~3 lines — needs a malformed `.env` in
  CWD), plus defensive-only arms (`decimal.rs`'s non-finite f64 guard — serde_json
  cannot emit NaN/∞). The process wiring itself (`main.rs`, `run_stdio`, `waiting`)
  IS covered — by `tests/process_stdio_tests.rs` spawning the real binary. Don't
  chase the rest; add real tests elsewhere instead.
- **Coverage state:** **93.58% lines Linux / 93.62% Windows** (regions 93.17 / 93.25) against the CI-enforced 90% floor — a ≥ 3.58 pt bank on both platforms; figures are kept current with the gates and carry no dates (CI is the live authority between updates). The platform gap is structural and small: `client.rs`'s Linux-only `madvise` hardening is cfg'd out on Windows, while `deposits.rs` covers slightly better on Windows (one cfg-dependent line); the Linux figure is the enforced one and both sides pass with margin. A 95% stretch target was tried and **deliberately declined** (2026-09-24 campaign): the remainder is timing-locked (liveness windows need 60 s+ real time), defensive-only (unreachable envelope/guard variants), or flake-prone (accept-error races); injectable-timing / API-widening refactors were refused as coverage-only contortions — extraction-for-testability that stands on its own design merits (`liveness_deadline_exceeded`, `CompletionRateLimiter`) is the accepted alternative.
- The floor is the enforced truth; the measured figure moves with every suite change —
  when in doubt, run the local summary before pushing.

### Running subsets

```bash
cargo test --test types_tests          # 128 type/enum deserialization + Display-form tests
cargo test --test validation_tests     # 54 input validation tests
cargo test --test client_tests         # 11 client/credential tests
cargo test --test integration_tests    # 17 integration tests (incl. both HTTP transport tests + the masking-description tripwire)
cargo test --test hmac_tests           # 10 HMAC signature correctness + AppSec tests
cargo test --test secret_tests         # 5 secret zeroization tests (4 run + 1 ignored — UB-check-exempt)
cargo test --test uri_injection_tests  # 11 URI path traversal & injection tests (incl. percent-encoded forms)
cargo test --test url_encoding_tests   # 10 URL encoding safety tests
cargo test --test retry_tests          # 7 retry-classification + ClientError Display tests
cargo test --test api_resilience_tests # 8 malformed API response resilience tests
cargo test --test proptest_tests       # 9 property-based tests via proptest
cargo test --test prompt_tests         # 9 prompt tests
cargo test --test identity_snapshot_tests # 1 (+1 ignored generator) — the complete LLM-visible MCP surface pinned to tests/common/identity_snapshot.json

# Mock-upstream suites (tests/common/ — the centralized in-process TokenSpot
# double: middleware-layered hyper server + drift-shaped fixture table):
cargo test --test public_tools_tests      # 14 — all public tools over the mock
cargo test --test private_tools_tests     # 21 — private reads + signed-request contract (incl. verbatim hex deposit-address ids)
cargo test --test destructive_tools_tests # 15 — request shapes, idempotency proofs, masking (two ~1.5 s backoff tests)
cargo test --test client_retry_tests      # 5 — retry machinery over real HTTP
cargo test --test resources_tests         # 13 — resources + MarketsCache one-hit proof + served-MIME/categorized-failure pins + system_status + WS-seeded ticker/kline arms
cargo test --test inband_error_tests      # 20 — the in-band Json::Error arm of every private tool family (isError + structured type/code + one-hit fail-fast; 11 of them macro-generated)
cargo test --test server_e2e_tests        # 19 — full-stack duplex e2e: the ten spec contracts + server/discover opener/legacy boundary + degradation/dispatcher drivers + the four text prompts + every completion arm + the rate-limit window
cargo test --test ws_lifecycle_tests      # 1 — the WS run-loop over a local server: frames, Ping→Pong, Binary absorbed, clean/unclean closes, re-subscribe (env-global: single lifecycle test)
cargo test --test process_stdio_tests     # 5 — the real binary over piped stdio; EOF → graceful exit; invalid RUST_LOG → fallback filter still serves; default RUST_LOG → rmcp=error stdio scope (-32602 over stdout, no stderr duplicate); legacy TOKENSPOT_* env names still configure the server + EXCHANGE_* primary wins when both are set
cargo test --test pii_masking_tests        # 4 — EXCHANGE_MASK_PII default-on over the mock (account/api-key/code reads; the create_code case retired to the refusal suites 2026-10-31)
cargo test --test embedded_prompt_tests    # 5 — embedded prompt blocks: portfolio full/balances-only/Err; trading snapshot w/ MarketsCache reuse + Err

# 274 unit tests are embedded in src/ next to the code they verify
# (coverage areas: prompt builders + the prompt↔schema guard + the R3
# structured_prompt_blocks assembler, address masker
# incl. env parsing, the env compat reader (primary-wins + ordered legacy aliases),
# WS parser/concurrency/jitter/kline/liveness, resources,
# completion rate limiting, transport — connection cap, JSON-RPC over HTTP:
# legacy-session echo and 2026-07-28 stateless handshakes — and query helpers).
# Property tests that share generators: run single-threaded —
cargo test --test proptest_tests -- --test-threads=1
# Arithmetic: this list sums to 677 (675 run + 2 ignored inside suites: the secret suite's 1 + the snapshot fixture generator).
# The remaining 2 of the 679 headline are IGNORED DOC-TESTS (the `macros.rs`
# examples) — not a `--test` suite, hence not enumerated above.
```

### Test-location policy

WebSocket parser and concurrency tests live in `src/ws/parser_tests.rs` / `src/ws/concurrency_tests.rs` as embedded `#[cfg(test)]` modules — they access private `_test_*` helpers on `WsState` that are intentionally not part of the public API. (A previous arrangement with separate `tests/ws_*.rs` files never compiled — dead code, undetected. Embedded keeps tests close to the code and immune to that failure mode.)

### Test style

- **Foreign-API traps (from the coverage campaign's compiler ledger):** `expect_err`/`unwrap_err` need the Ok type to derive `Debug`; check the VENDORED crate for version-sensitive signatures before writing calls (e.g. `accept_async` returns the stream alone in tokio-tungstenite 0.30); async child-process IO needs `tokio::process::Command` + `tokio::io` traits (`Stdio` comes from std — tokio's re-export is private); `CARGO_BIN_EXE_<name>` keeps the binary name's dashes verbatim; `.send()` on `WebSocketStream` needs `futures_util::SinkExt` in scope.
- **Genuine transport errors without a mock**: loopback port 1 (`127.0.0.1:1`) refuses instantly on every platform — a real `reqwest::Error` for `Http`-variant paths, no harness needed (precedents: `from_http_maps_http_error_with_connect_flag`, `exhausted_retries_annotate_http_transport_terminal_error`).

- **Names are behavior sentences**: `<subject>_<scenario>_<outcome>` in snake_case — `recv_window_non_numeric_falls_back_to_default`, `truncated_completions_report_has_more_and_total`. A reader should predict the assertion from the name.
- **Tests must test their names.** If it's called `case_insensitive_false_value`, it must actually exercise `FALSE`/`False`/`fAlSe` — not a different case the adjacent test already covers (the L1 lesson: two near-duplicate tests silently tested nothing of the sort).
- **Every fix lands with its regression test** — written to fail on the pre-fix code — and regression tests pin exact artifacts where possible (e.g. the masking fuzz-crash input `I2UӵJMAP`, decimal 28-significant-digit rounding).
- **Assert with context**: `assert!(cond, "...got: {value}")` / `assert_eq!` for the better diff; on `Result`, `expect("message naming the broken invariant")` — never a bare `unwrap()` (see the Code rules).
- **Test boundaries explicitly**: edge lengths, `0`/`half`/`max` jitter bounds, liveness at 59/60/119/120 s, pagination caps.
- **No ambient-environment dependence**: tests must not depend on the developer's `EXCHANGE_*` env (either prove independence in a comment — see `cancel_token_before_connect_returns_immediately` — or use the test-only override channel like the masker's `MASKING_OVERRIDE`).
- **Parallel-safe by construction**: prefer instance state over global statics (the `CompletionRateLimiter` extraction); when a global is genuinely shared, one test covers the whole lifecycle with a comment saying so.
- **Encode standards as contract tests**: conventions get mechanical enforcement, not just documentation — the `Example:`-line check, the prompt↔schema guard, and the negotiation echo/fallback test pair all fail the suite if violated.
- **Comment the *why*, cite provenance**: unusual structure gets one line (`// Session header is read BEFORE .text(): reqwest::text() consumes the response`); regression tests cite their origin (e.g. `// found by the masking fuzz campaign`).
- **Property tests** (proptest) run single-threaded when they share generators; validators additionally carry never-panics properties.
- **Location follows the boundary**: embedded `#[cfg(test)]` for private internals (WS policy above); `tests/*.rs` for the public crate surface; transport tests are feature-gated (`#[cfg(all(test, feature = "transport-http"))]`) so `--all-features` CI exercises them.


## Fuzzing

Full program record, open items, campaign history, and the Windows/WSL platform notes live in [`fuzz/README.md`](fuzz/README.md). Quick start:

```bash
cargo +nightly fuzz run --sanitizer none validators -- -max_total_time=60
```

## Manual smoke — MCP Inspector

The automated gates are `cargo test`/clippy/fmt, the coverage floor, and the weekly fuzz job; the inspector run is the one **deliberate manual** gate. Two modes with different prerequisites: **GUI** (Node.js ≥ 18) and the **headless prompt smoke** (any Python ≥ 3.6 — no Node involved).

```powershell
# PowerShell — the -ExecutionPolicy Bypass flag is REQUIRED (default policy
# blocks unsigned local scripts) and process-scoped: no system setting changes.
powershell -ExecutionPolicy Bypass -File scripts\mcp_inspector_test.ps1
# Git Bash / WSL:
bash scripts/mcp_inspector_test.sh
```

What it does: builds the release binary (default features — stdio, which is what the inspector drives) and opens the official inspector UI attached to the server over stdio.

### Headless prompt smoke — `--prompt-smoke` (Python ≥ 3.6, no Node)

`scripts/prompt_smoke.py` (stdlib only) drives the stdio server over raw newline-delimited JSON-RPC and verifies the R3 embedded-resource prompt end-to-end — end-to-end; the mechanical way to re-verify prompt wiring after touching the prompts module.

```bash
# WSL / Git Bash — builds first; --skip-build reuses the existing release binary
bash scripts/mcp_inspector_test.sh --prompt-smoke [--skip-build]

# PowerShell (finds python or py; points to the WSL variant if neither exists)
powershell -ExecutionPolicy Bypass -File scripts\mcp_inspector_test.ps1 -PromptSmoke [-SkipBuild]

# Degradation mode — force the text-only fallback (B4) instead of the embed:
EXCHANGE_BASE_URL=https://example.com bash scripts/mcp_inspector_test.sh --prompt-smoke --skip-build
```

What it does: `initialize` handshake, then `prompts/get portfolio_review` twice (cold + warm — every run spawns a fresh server, so the first fetch pays the connection-pool/TLS warm-up), the `include_trades=false` variant, and the three sequential tool calls the embed replaces. The mode is sniffed from the response: any resource message ⇒ **EMBEDDED** (asserts 3 resources / 6 messages default, 1 / 4 balances-only — exact URIs, `application/json`, trailing instructions); none ⇒ **DEGRADED** (asserts the 2-message text-only shape incl. the `symbol='all', status='new'` instruction). **Both modes are successes** — B4 degradation is designed behavior; a `prompts/get` *protocol error* is the only hard failure. Exit 0 = verified; 1 = unexpected shape (paste the full output into the task that prompted the run).

**Credentials:** same discipline as the GUI smoke — the script runs against your real account (three private GETs: `balance_list`, `my_trades`, `order_history`; read-only, nothing destructive).

Measured baseline (2026-09-17, live): warm `prompts/get` 352 ms vs 731 ms for the three sequential tool calls — ≈2× per invocation; the ≈1 s cold fetch is pool/TLS warm-up, not R3-specific. Re-measured the same day on the rmcp-3.4 build (pin-review smoke): warm 276 ms vs 476 ms — +200 ms ≈ 1.7×. Third run, post-`trading_analysis` embed: warm 377 ms vs 565 ms — +187 ms ≈ 1.5×. Three runs, consistently favorable; `trading_analysis` itself is pinned by the mock contract (`embedded_prompt_tests`), not this portfolio-driven smoke.

**Credentials — read this before clicking:** the server auto-loads `.env` from the repo root (dotenvy) and inherits your shell environment, so the inspector session runs against your **real account**. `.env` holds real secrets — never paste, commit, or echo its contents anywhere. Smoke discipline: read-only tools only (`get_server_time`, `get_markets`, `get_balance_list`); the destructive tools are live in this UI (the burn-address guard covers only the canonical sample address).

The smoke **passes** when:

1. Connect succeeds and `tools/list` shows all 40 tools
2. One public tool returns data (`get_server_time`)
3. One private read returns data (`get_balance_list`) — proves the HMAC-signed path through a real client
4. Prompts tab: render `portfolio_review` — verifies template rendering verbatim (the `[System]`-prefixed rules message + the step instructions; see README → Prompt Security Disclosure for why roles are `user`-only). The headless `--prompt-smoke` mode above verifies the same prompt's wire shape without the UI — this item stays for visual rendering in a real client
5. The server exits cleanly on disconnect (no orphaned process)

### Upstream drift protocol

- **The wire is the arbiter; the docs are the claim.** Live-observed behavior outranks documentation. Adapting code to it requires a drift-table row (README → API drift register) **and** a fixture shaped by it **in the same PR** — the fixture table and the drift table are co-maintained, or the mock drifts into fiction.
- **Defensive wire tolerance is deliberate, not sloppy:** response structs are lenient (no `deny_unknown_fields`) so undocumented extras are dropped (the implicit firewall); ids/counts/decimals parse through tolerant visitors (`IdVisitor` numeric/hex, `count_visitor`, `DecimalNumber`) so documented-but-odd forms are absorbed. Tighten a visitor only with a drift row proving the form is gone from the live wire. Param structs stay strict — the client speaks there.
- **Live probes are read-only, always:** every `get_*` tool plus `ws_status` is safe; the destructive/mutating roster (`place_order`, `cancel_order`, `cancel_all`, `create_withdrawal`, `create_code`, `cancel_code`, `deposit_code`, `create_deposit_address`) is mock-proven only — never exercised against the exchange. The canonical regression probe is the not-found triple (`order#1`, `withdraw#1`, `code#999`): in-band error path + stdio stderr hygiene in one shot.
- **Observation dates in the drift table are permanent records** (they anchor what was seen, and when); the only mutable stamped numbers in this repo are gate figures, and those live on the release-truth cycle (see Documentation & decision records).

## Architecture

```
src/
├── main.rs                  # Entry point (8 lines — dispatches to bootstrap modules)
├── lib.rs                   # Library re-exports
├── client.rs                # HTTP client with HMAC auth, retry, secret zeroization, key entropy validation
│
├── exchange/                 # The TokenSpot dialect's constants — single source of truth for every exchange-specific literal
│   ├── mod.rs               # Module root + the strict EXCHANGE selector (resolve_dialect)
│   ├── endpoints.rs         # 37 REST paths (values pinned by the mock fixture router)
│   ├── env_names.rs         # Env-var names as primary/legacy-alias pairs + the CompatEnv compat reader
│   ├── headers.rs           # TS-API-* auth-header names
│   ├── resource_uris.rs     # tokenspot:// URI family + embedded-prompt URIs
│   ├── tool_names.rs        # Cross-referenced tokenspot_* wire names
│   └── urls.rs              # REST + WebSocket base URLs
│
├── bootstrap/               # Process bootstrap
│   ├── mod.rs               # Module root
│   ├── http_guard.rs        # bearer-token guard (SHA-256 digest compare; outermost middleware — 401 before 403)
│   ├── logging.rs           # Tracing/logging initialization (dotenv loaded BEFORE EnvFilter; class-closed stdio default)
│   ├── signals.rs           # OS signal handling
│   └── transport.rs         # Stdio / HTTP dispatch; serve_http accept loop + connection cap + Origin/Host guard wiring
│
├── types/                   # Type definitions
│   ├── mod.rs               # Module root
│   ├── enums.rs             # Enums with serde round-trip + Display (response enums carry #[serde(other)] Unknown)
│   ├── decimal.rs           # DecimalString/DecimalNumber + lenient number-or-string deserializers
│   ├── response_structs.rs  # 20+ API response structs (lenient ID/count/block fields for known drift)
│   └── wrappers.rs          # list_result! macros + MCP output wrappers
│
├── ws/                      # WebSocket subsystem
│   ├── mod.rs               # Module root
│   ├── client.rs            # Background WS client: auto-reconnect, pong-verified liveness, jitter
│   ├── state.rs             # Shared WS cache (tickers, orderbooks, klines, trades) + drop diagnostics
│   ├── types.rs             # WS message types + live-verification notes
│   ├── concurrency_tests.rs # Embedded concurrency tests
│   └── parser_tests.rs      # Embedded parser safety tests
│
├── mcp_tools/               # MCP tool implementations (40 tools)
│   ├── mod.rs               # Server struct, completions (+ MarketsCache), ServerHandler impl
│   ├── macros.rs            # tool_call!/tool_call_with_mask! macros — eliminate ~200 lines of boilerplate
│   ├── params.rs            # 27 tool parameter structs with deny_unknown_fields (+ newtype decision note; StreamListParams — the 28th — lives in websocket.rs)
│   ├── public.rs            # 11 public market tools
│   ├── account.rs           # 5 account tools
│   ├── trading.rs           # 6 trading tools
│   ├── deposits.rs          # 6 deposit tools
│   ├── withdrawals.rs       # 3 withdrawal tools
│   ├── codes.rs             # 6 TokenSpot code tools
│   └── websocket.rs         # 3 WebSocket tools + embedded tests
│
├── mcp_resources/           # MCP resource definitions
│   ├── mod.rs               # Module root
│   └── handlers.rs          # list/read + templates + path-traversal guard + percent decoder
│
├── mcp_prompts/             # MCP prompt templates
│   ├── mod.rs               # Module root
│   └── handlers.rs          # 6 prompt handlers + validators + embedded tests
│
└── utils/                   # Shared utilities
    ├── mod.rs               # Module root
    ├── address_masker.rs    # Address/code masking (UTF-8-safe) + embedded tests
    ├── pii_masker.rs        # PII masking (email, names, client ids, network masks) + disclosure notes + embedded tests
    ├── validators.rs        # validate_* functions incl. chain-aware address checks
    ├── helpers.rs           # build_query, query_param helpers, json_pretty
    ├── errors.rs            # ClientError → McpError + in-band tool-result mapping
    └── tool_output.rs       # Json<T> wrapper enabling in-band tool errors (outputSchema-preserving)
```

## Project conventions

### Code

- **No `unwrap`/`expect` outside test modules.** In tests, prefer `expect` with a message that names the broken invariant.
- **Error variants with appendable context use manual `From` impls** — thiserror's `#[from]` derive rejects variants carrying fields beyond `source`/`backtrace`; when a variant needs one (the `Http { source, context }` reshape), write `impl From<…>` beside the `InvalidHeaderValue` precedent, constructing with the context empty so the `?`/`.into()` conversion's Display stays byte-identical to the pre-field newtype. The payoff: `annotate_terminal` suffixes `[req <correlation>, N attempt(s)]` onto terminal `Api` **and** `Http` errors (the in-band message is support-ready); `Json`/config variants stay plain — local failures have no upstream round-trip to correlate.
- **`#[must_use]` on all constructors** (`Secret::new`, `TokenSpotClient::new`, `TokenSpotServer::*`, `WsState::new/shared`) — discarding them is always a bug.
- **Every tool description carries an `Example:` line** — mechanically enforced by `all_have_descriptions` in `tests/integration_tests.rs`; new tools cannot drift.
- **Every masking tool discloses its flag** — descriptions name the governing env var (`EXCHANGE_MASK_ADDRESSES`/`EXCHANGE_MASK_PII`), responses carry a per-response `masking_note` (`Option`, serialized away when masking is off), the server `instructions` state the global policy + anti-reconstruction rule, and `masking_tools_name_their_flag_in_descriptions` (integration_tests) fails CI when a new masking tool forgets the description line.
- **Prompt instructions must match real tool params** — `prompt_tool_instructions_match_param_schemas` parses every `Call <tool> with k=v` line from generated prompts and validates against the tool's param struct.
- **Enum strictness is asymmetric by design**: *input* enums stay strict (unknown user input → `-32602`), *response* enums carry `#[serde(other)] Unknown` (one new upstream status must not kill a whole response).
- **Lenient deserializers absorb the documented API drift** (`DecimalNumber`, `id_from_number_or_string`, …) — extend them rather than adding bespoke `deserialize_with` impls. The live API returns decimal quantities as strings and both numeric and hex IDs (README → API Type Inconsistencies).
- **`Default` impls delegate to `new()`** — never duplicate initializer lists.
- **Minimal visibility, promoted in place on second consumer.** Items stay private until a second module needs them; then promote to `pub(crate)` **in the home module** — smallest diff, no public-API growth, no drift-prone copy (2026-10-27 precedent: `address_masker`'s boundary helpers + env parser → `pii_masker`, with the doc-noted "semantics can never drift" guarantee). Extract a shared module only at a third consumer. Reserve `pub` for the cross-crate verification surface — `tests/`, `fuzz/`, `benches/` import the library as external crates (as does the bin: `src/main.rs` links the lib the same way, which is why the `bootstrap::*` entry points stay `pub`), which is why validators, maskers, `build_signature`, and the WS constructors are `pub` — and downgrade opportunistically when a PR touches a `pub` item whose external consumer no longer exists (existing practitioners: `utils/helpers.rs` is all `pub(crate)`, `parse_kline_key` is `pub(crate)`).
- **Identifier fields pass through as strings, verbatim** (`DepositAddress.id`, `MarketTrade.id`, `MyTrade.order_id`, pending-trade `id`) via `id_string_from_number_or_string` — no base conversion (hex stays hex, casing preserved; numbers stringify). The same holds on the request side: a by-id tool parameter is a `String` forwarded verbatim (`DepositAddressIdParams.id`), never an integer that would force a base conversion. Rationale: ids are opaque and their numeric forms exceed f64's 2^53 exactness — float-based JSON consumers silently corrupt them (16 of 17 corrupted in a live 2026-09-11 observation). Boundary rule: only TokenSpot identifier fields; counts (`trades_count`) and catalog ids (`FiatMethod.id`) stay numeric.
- **The canonical sample TRX address is `T9yD14Nj9j7xAB4dbGeiX9h8unkKHxuWwb`** (TRON's official burn address) — use it wherever a TRX address appears in fixtures, examples, or docs; never real account addresses, never invented look-alikes. It doubles as a safety tripwire: `validate_withdrawal_address` hard-rejects it, so an LLM that hallucinates a documentation address into `create_withdrawal` (or the withdraw prompt) fails loudly instead of destroying funds — see README → "Sample address convention". Default-on; the operator opt-in is `EXCHANGE_ALLOW_BURN_ADDRESS=true` (exact-true semantics — deliberately the inverse polarity of `EXCHANGE_MASK_ADDRESSES`, since this unlocks fund destruction: near-misses must not enable it).
- **New sample addresses join the existing guard — never a new one.** If a fixture or example needs a canonical address on another chain (e.g. a BTC or ETH burn address), add it to the withdrawal-address guard in `validators.rs` (promote `TRON_BURN_SAMPLE_ADDRESS` to a const slice at that point), gated by the **same** `EXCHANGE_ALLOW_BURN_ADDRESS` env — per-address envs are forbidden. Obligations when adding: extend the guard test, name the address in README → *Sample address convention*, and keep the rejection message pointing at the single opt-in. One env, one policy: default-deny, exact-`true` to open.

### Protocol & dependencies

- **rmcp is deliberately pinned under review policy** (`Cargo.toml` comment): rmcp minors have broken builds before (rust-sdk#813). Bump only after checking the changelog against our API surface and running full gates + a live smoke.
- **No tool-version manager (`mise`-style) — declined.** rustup already owns Rust toolchains (mise itself defers to it for Rust), and the two optional smoke utilities (Node ≥ 18, Python ≥ 3.6) have generous floors with nothing to unify. Revival condition: a genuinely polyglot contributor toolchain emerges.
- **License-table verification** (README → License is dep-bump-coupled — re-verify alongside dependency audits). The shipped graph is the README License basis — `cargo tree --all-features -e normal`, **204 crates** (`scripts/analyze_licenses.sh` prints it; the fuzz crate's own graph prints alongside). To classify any single crate: `cargo tree --all-features -e normal --target all -i <crate>` — nothing printed ⇒ **not shipped**; retry with `-e normal,dev,build` — a printed inverse path (e.g. `zerocopy ← half ← ciborium ← criterion ← [dev-dependencies] single-tenant-crypto-exchange-mcp-server`) ⇒ **dev/build-only**; still nothing but present in `Cargo.lock` ⇒ a **lock orphan** from a past resolution (stale entry, unreachable by any edge kind). `cargo deny check` (all four subchecks) must stay green — the `deny.toml` allow list is the permissive set, every entry load-bearing. Note: `cargo license` (even with `--avoid-dev-deps`) is lock-scoped and cannot compute the production graph — do not use it as the shipped-graph basis.
- **Initialize version-negotiation contract** (SDK design, pinned by the two HTTP integration tests): `initialize` echoes a client's *supported legacy* version (`2025-06-18 → 2025-06-18`) and falls back to newest legacy (`2025-11-25`) for stateless-core (`2026-07-28`) or unknown versions — stateless routing is per-request, not via initialize. **Sanctioned pattern for initialize-time telemetry:** override the defaulted `ServerHandler::negotiate_initialize` (rmcp 3.3+); do **not** override `initialize` and duplicate the version rule — that trap is what [rust-sdk#1247](https://github.com/modelcontextprotocol/rust-sdk/pull/1247) closed.

### Security architecture — "client's funds first"

**Finding IDs** — the pre-release security audit's register (report deleted
after embedding; the full register — F-1…F-10 findings, O-1…O-8 operator
notes — survives only in the private pre-publication history: the public
repository is published as a squashed history, so the register is not part of it). The
IDs are retired from code and config comments (they use self-describing
names); they appear only here and in the declination table below:

| ID | Was | Status |
|---|---|---|
| F-1 | No Origin validation on the Streamable HTTP transport (spec MUST) | **Resolved** — Origin/Host allowlist guards (`EXCHANGE_ALLOWED_ORIGINS`, loopback-triple default, no disable) |
| F-2 | No authentication on the HTTP transport (spec SHOULD) | **Resolved** — bearer-token guard (`EXCHANGE_HTTP_TOKEN`, SHA-256 digest compare) + hard refusal of unauthenticated non-loopback binds |
| F-3 | Retry backoff exponent unclamped (≈8.5 min worst-case stall) | **Resolved** — exponent clamped at 5 (≤16 s per sleep), test-pinned |
| F-4 | Tool invocations not rate-limited at the MCP layer | **Formally declined** (funds-first) — rationale and revival conditions in the declination table below |
| O-3 | `create_code` irrecoverability under masking (masked code unrecoverable via any API) | **Resolved** — the funds-first refusal gate, keyed to `EXCHANGE_MASK_CODES` |

The pattern governing MCP-capability adoption: every protocol surface is judged
by one question — **does this increase risk to the client's funds?** This
server brokers exchange access (trading, withdrawals, codes) whose
destructive-path defenses are intent-blind by construction: validation proves
*validity*, never *intent* — the founding instance is the fuzzy-completions
decline in the table below. Any capability that adds a channel for server-side
content to steer the model, the user, or a suspended interaction is declined
by default; anything adopted ships with mechanically enforced guardrails.

**Adopted with guardrails** (the pattern's positive half):

- **Completions** — input-validated and rate-limited, per the spec's security
  MUSTs (`validate_completion_input`, 30 req/min).
- **Structured tool outputs** — `outputSchema`-preserving types with in-band
  execution errors the model can read and react to.
- **Embedded prompt resources** — read-only analysis prompts only;
  non-sensitive payload types (D3 policy), `audience: ["assistant"]`
  annotations, automatic degradation; destructive prompts keep live
  tool-call pre-checks.
- **PII masking** (`EXCHANGE_MASK_PII`, default on, independent of
  `EXCHANGE_MASK_ADDRESSES`) — account email (`u***@***.tld`), nickname and
  API-key label (`F***`), TokenSpot-code `client_id` (`63...27`), API-key IP
  allowlist (`***/24` — prefix lengths kept, client IPs hidden). Field set
  fixed by a full api-docs.tokenspot.com audit (2026-10-27): the documented
  API exposes **no** phone or Telegram `screen_name` fields, and undocumented
  response fields are dropped by serde at deserialization (response structs
  carry no `deny_unknown_fields`) — the *implicit firewall*; re-audit the field
  set (and model + mask any newcomer in the same change) whenever a docs
  revision adds such fields. `uid` stays unmasked by
  decision: it is the signing identity (`TS-API-API-KEY`) and an operational
  handle for key management, not direct PII.

  **Masking-shape provenance** — which shapes mirror external conventions vs
  are this project's own design (all leak budgets deliberate; LLM-context
  exfiltration is the threat model):

  | Shape | Provenance |
  |---|---|
  | Fiat `first6...last4` | **PCI-DSS Req 3.3** display rule (normative) |
  | Codes `first5`+same-length stars | **TokenSpot's own server-side masking** (docs' view/history examples) — deliberately matched |
  | Crypto `first4...last3` | Common crypto-UX truncation idiom (explorers/wallets) — practice, not spec |
  | Email `first1***@***.tld` | **Project design** (dashboard idiom, budget: 1 local char + TLD; registrable domain treated as personal data) |
  | Names `first1***` per token (`John Doe` → `J*** D***`) | **Project design** (recognition without reconstruction) |
  | IDs `first2...last2` | **Project design** (≤4-char leak: counterparty correlation, not identification) |
  | `network_mask` `***/len` | **Project design** (0 address chars; prefix length = the operationally useful fact) |

  Every shape is pinned byte-exactly by unit tests (`pii_masker`,
  `address_masker`) — the convention cannot drift silently.

**Declined MCP-spec surfaces** (each with rationale and revival conditions):

| Surface | Declined because (funds-first) | Revival conditions |
|---|---|---|
| Sampling — server-driven calls into the client's LLM | Server-chosen prompts/content driving the client's model is an indirect-injection amplifier one step from destructive tools; nothing can bind sampled output away from tool calls | Only a read-only workflow where sampled output provably cannot influence any destructive tool call — none exists; the surface is deprecated in 2026-07-28 regardless |
| Elicitation — server-initiated requests for user input | A server-initiated UI channel rides the client's trusted chrome: a compromised flow could solicit approvals or secrets under curated context. Confirmations stay in-conversation, where the user sees the full picture | Only behind a client that renders elicitation as untrusted — and never for credentials or withdrawal/order confirmation |
| Tool-call rate limiting (spec Tools Security **MUST**, audit F-4; declined 2026-10-29) | **Funds-first**: a limiter on `tools/call` throttles exactly the calls that protect the client's funds — a burst of `cancel_order`/`cancel_all`/`cancel_code` during a market event or against a misbehaving agent must never queue behind a local token bucket. Upstream rate limits still meter the account and their 429s surface in-band (the LLM sees them and self-corrects); the HTTP connection valve bounds concurrency; destructive tools are validation-gated before any HTTP. A scoped limiter exempting the cancellation families was considered and rejected — per-tool rate classes would put a misconfiguration surface on the funds-critical path, to defend against the one attacker this deployment has (a runaway local agent) whom the exchange already meters | A multi-user deployment, or a certifier/client that requires a local meter — then a limiter whose cancellation families bypass it by design |
| MRTR `inputResponses` — multi-round tool results | Suspended tool interactions hold server state across client turns and widen the attacker-controlled string surface (why the fuzz plan gates these structs behind its post-2026-07-28-surfaces open item — see fuzz/README.md → Status & Open Items) | Land the `handles.rs` fuzz target first (fuzz/README.md → Status & Open Items) |
| Tasks extension / server-minted handles | Durable opaque handles echoed back by clients are a forgery/confusion class, plus long-lived server state; every tool today completes within its request | Genuine multi-session workflows, and only after the post-2026-07-28 fuzz surfaces are covered |
| Roots & Logging | Never requested, even before the 2026-07-28 deprecation — filesystem roots on a trading server is pure exfiltration surface | Never (spec-deprecated) |

Not adopted for **scope, not security**: resource subscriptions — the
WebSocket cache already refreshes server-side; `resources/read` stays
pull-based per client.

**Declined internal features — the same test applied to non-spec surfaces:**

| Feature | Declined because (funds-first / viability) | Revival conditions |
|---|---|---|
| Fuzzy completions (GLM P2.5, declined 2026-09-11) | Fuzzy matching silently redirects a typo to a *different-but-valid* instrument while the destructive-path defenses are intent-blind — the founding instance of this principle. Exact-prefix matching (case-insensitive, MarketsCache-backed) covers the need | Read-only tools' arguments only (never any argument of a destructive tool), similarity threshold ≥ 0.8, min prefix ≥ 4 |
| `reload_credentials` hot reload (deleted 2026-09-11) | Non-viable on four counts: the post-M8 clone architecture would split auth state across connections; no trigger path; no single-user use-case; the implementation ignored the API UID variable (`EXCHANGE_API_UID`) and dotenvy never overrides already-set env vars | If hot-reload ever becomes real, design fresh — do not resurrect the deleted implementation |
| LLM-facing retry chatter (2026-10-29): mid-retry `notifications/progress`, "retried N times" notes on successful calls, elapsed-time in exhausted-error annotations | A `tools/call` is one request-response — mid-retry updates need a client-supplied `_meta.progressToken`, which none of the supported clients send; success-path notes pollute every `outputSchema` for information the model cannot act on (the call already succeeded); the exhausted path already carries correlation id + attempt count in the in-band error, which is the actionable part. Operators get the full per-round trace in stderr (`WARN Retrying transient error`, correlation id + `delay_ms`) | A client that actually sends `progressToken`, or sustained-outage UX pain → emit `Peer::notify_progress` per retry round (verified present in rmcp 3.7 vendored source) and revisit the terminal annotation then |

### Documentation & decision records

- **Canonical doc map:** README (operators) · CONTRIBUTING (contributors) · SECURITY.md (vulnerability disclosure) · CODE_OF_CONDUCT.md (community conduct) · ACCESSIBILITY.md (accessibility statement) · CHANGELOG.md (release record) · AGENTS.md (AI-agent entry layer) · `fuzz/README.md` (fuzz program). The SEP2026 plan and findings register were deleted on 2026-09-12 after embedding (residuals embedded in this file and `fuzz/README.md`; declined decisions → the Security architecture section above), and the embedded-resources proposal on 2026-09-17 after implementation (residuals embedded likewise) — same convention as every other closed analysis doc.
- **Declining is a decision — record it.** Rejected/deferred work stays documented with rationale and revival conditions (e.g. the fuzzy-completions, `reload_credentials`, and MCP-spec declinations in the Security architecture section above; the newtypes deferral in `params.rs`'s module doc). Withdrawn claims are recorded the same way (e.g. the "private GETs are not retried" audit claim — false; both GET paths wrap `retry`, test-pinned in `client_retry_tests`).
- **Closed analysis docs are deleted after their content is embedded** — unique artifacts land wherever their context belongs (README, `fuzz/README.md`, CONTRIBUTING); the originals are deliberately not linked, since the internal iterations predate the public release history.
- **Docs carry current gate truth, never timestamps:** mutable gate figures (test counts, measured coverage, roster/param counts) are kept current in the docs — bumped in the same commit whenever the gates move — and carry no dates; CI output is the live authority between updates. Event/observation dates (incidents, drift rows, verification campaigns, decision records) are permanent history and keep their dates. Audit/evidence reports are submission-time artifacts, not repo residents — durable findings are embedded (this file, README, `fuzz/README.md`) and the standalone reports deleted (`AUDIT_REPORT.md`, `EVIDENCE_BUNDLE.md`, removed 2026-11-03).
- **Line endings are LF** (`.gitattributes`); `.ps1` scripts are the sole CRLF exception. Five layers enforce it: `.gitattributes` (VCS normalization), `rustfmt.toml`'s `newline_style = "Unix"` (formatter), `.editorconfig` (editor — `end_of_line`, `insert_final_newline`, `trim_trailing_whitespace`, `charset = utf-8`; markdown keeps trailing spaces for hard breaks), the CI `line-endings` job (gate), and `scripts/configure_git_local.sh` (clone-local git config — `core.autocrlf=false` so a global `true` cannot fight the attributes, `core.eol=lf`, `core.filemode=false` for WSL-on-drvfs, `core.safecrlf=warn`; run it once after cloning — git never reads config from checked-in files, so the repo cannot enforce this, only script it). Windows contributors: the attributes normalize on commit regardless.

### Skill store

- `.agents/skills/` is the canonical store (cross-IDE: per-machine symlinks, e.g. `.claude/skills/ → .agents/skills/`). Project-authored skills are git-tracked: the `exchange-mcp-server-*` governance skills and the `address-verification-*` chain-standard knowledge family (both ship with the repo); npx-installed community skills and `skills-lock.json` stay untracked (see `.gitignore`).
- Community skills with a user-global twin (`rust-mcp-server-generator`, `websocket-engineer`) load via **junctions into the user-global npx store** (per-machine wiring, `mklink /j`) — their content follows upstream on `npx skills update` and is never edited in place. Repo-specific overrides live in the `exchange-mcp-server-*` skills (e.g. the generator's rmcp-0.8/anyhow/unscoped-tracing templates are superseded here by `exchange-mcp-server-conventions`, including the stdio logging rule).

## Releases

- **`CHANGELOG.md` is the release record** (Keep a Changelog, Semantic Versioning). Every user-visible change adds its line under *Unreleased* in the same commit as the change; a release turns that section into the tag's heading (with its date) and that text becomes the GitHub Release body — the Release workflow's generated notes are only the fallback when a release is cut without one.
- **Cutting a release:** bump `Cargo.toml`'s `version` (the lockfiles' root entry follows on the next build), move the changelog's *Unreleased* section under the new tag heading with its date, bump the README download/install examples' tag, **regenerate the identity snapshot** (`cargo test --test identity_snapshot_tests -- --ignored regenerate_identity_snapshot` — `serverInfo.version` and the two `instructions` strings embed the version; the pinned test fails until it is regenerated), run the full gates, commit (`chore(release): …`), tag `vX.Y.Z` on `master`. No other test carries a version literal: the e2e handshake pin reads `CARGO_PKG_VERSION` directly, so the snapshot fixture is the one place a hand-reviewed version lands. The tag push runs the Release workflow: it builds Linux and Windows binaries with `--all-features`, smokes each one (banner on stderr, an `initialize` answer on stdout, a clean exit on stdin EOF), packages binary + `LICENSE` + `NOTICE`, publishes `SHA256SUMS`, and creates or updates the Release. Binaries are unsigned — the README tells users to verify the checksums.
- **Breaking changes** go under an explicit *Changed*/*Removed* heading and move the major version (the legacy `TOKENSPOT_*` environment names, for instance, are removed in 2.0.0).

## Commit style

Observed convention: `type(scope): summary` — types `fix`/`feat`/`docs`/`test`/`refactor`/`chore`/`style`/`perf`/`bench`/`deps`; long-running efforts carry a scope tag (e.g. `fix(sep2026): …`). Commit messages should carry the *why* — they are the repo's decision record of last resort (e.g. the `reload_credentials` deletion; its disqualifiers are also embedded durably in the Security architecture section, since history may be squashed).

