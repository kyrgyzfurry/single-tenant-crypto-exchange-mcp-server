---
name: exchange-mcp-server-conventions
description: "House coding conventions for the exchange MCP server repository. Use when writing or reviewing Rust code in this repository. Keywords: conventions, house rules, visibility, macros, error handling, naming, tool patterns, logging, stdio, stderr, retry, serde, deny_unknown_fields, line endings, must_use"
license: Apache-2.0
metadata:
  last-reviewed: 2026-12-29
---

# Exchange MCP Server — Coding Conventions

Apply these rules when writing or reviewing code here. Canonical records: CONTRIBUTING.md → Project conventions, Security architecture; this skill is the quick-reference distillation.

## Visibility

- Keep items **private by default**; promote to `pub(crate)` in the home module only at the second consumer; extract a shared module only at a third.
- Reserve **`pub`** for the cross-crate verification surface (`tests/`, `fuzz/`, `benches/` import the lib externally) and the bin entry points (`src/main.rs` — keep `bootstrap::*` `pub` for it).
- Downgrade opportunistically when a PR touches a `pub` item whose external consumer no longer exists.
- Keep `publish = false` — never publish this crate to crates.io.

## Tool handlers: macro vs manual match

- Use **`tool_call!` / `tool_call_with_mask!`** for the standard fetch → (single-field mask) → wrap → or in-band error path (~30 tools).
- Hand-write the `match` when post-processing is multi-field, type-driven, or list-wise (precedents: withdrawals history, the `PiiMask` sites).
- **Never add a macro variant** for fewer call sites than it removes lines — a fourth macro needs >10 call sites.

## Error handling

- Map upstream/exchange failures the LLM should see to **in-band tool errors** (`Ok(Json::Error(..))`, `isError: true`); keep input validation a protocol error (`-32602`).
- Use **`thiserror`** for `ClientError`; do not introduce `anyhow`.
- **Never `unwrap()`/`expect()`** on untrusted-input paths in production code; in tests, `expect()` with a message naming the broken invariant.
- Prefer `.expect_err()`; use `.err().expect()` only when the Ok type is non-`Debug` (`Json<T>`) — clippy's `err_expect` lint stays silent for non-Debug types by design.
- Classify retries: retry 5xx, 429, connect/timeout; never 4xx. Retry destructive POSTs (`place_order`) **only** with a `client_order_id`; keep the backoff exponent clamped at 5 (≤16 s per sleep).
- **Never derive `#[from]` on a variant with extra fields** — thiserror allows only `source`/`backtrace`. When a variant needs an appendable context field (`Http { source, context }`), write a **manual `From` impl** (precedents: `InvalidHeaderValue`, `From<reqwest::Error>`), constructing with empty context so `?`/`.into()` Display stays byte-identical.
- **Annotate terminal errors:** suffix `[req <correlation>, N attempt(s)]` onto terminal `Api` AND `Http` errors (`annotate_terminal`); leave `Json`/config variants plain — local failures have nothing to correlate.

## Tool params

- Put **`#[serde(deny_unknown_fields)]` on ALL param structs** — including nested ones (`PaginationParams` — the attribute does not propagate) and ones living outside `params.rs` (`StreamListParams` in websocket.rs); be strict where the client speaks.
- Keep response structs lenient (no `deny_unknown_fields`) — the exchange speaks there.
- Pass the exchange's identifier fields through as opaque strings via `id_string_from_number_or_string` (hex stays hex, numbers stringify, no base conversion); keep counts (`trades_count`) and catalog ids (`FiatMethod.id`) numeric.
- Keep identifiers plain `String`, validated at the boundary by `utils::validators`; do not introduce `Symbol`/`Currency`/`Chain` newtypes — the decision record lives in `params.rs`'s module doc.

## Naming & docs

- Prefix every tool name with the dialect prefix — `tokenspot_` in this build, pinned by each `#[tool(name = …)]` attribute (test-enforced by `names_follow_convention`).
- Put an `Example:` line in every tool description (test-enforced).
- Write `///` for what/how on public items; use `//` for why (safety, workarounds, rationale). Prefer `#[expect(...)]` over `#[allow]` — it re-flags itself when the lint stops firing; use `#[allow]` only where `expect` is structurally impossible. Justify inline either way.
- Write code comments dateless and generic — state the standing rule, never the incident, a finding-ID, or the internal document that motivated it (docs may carry event dates; code comments never).
- Put `#[must_use]` on constructors whose discarded result is a bug (`Secret::new`, client/server/WS-state constructors — one-line `// :` rationale each).
- Keep docs carrying current gate truth — test/roster/param-struct counts and coverage figures bump in the same commit that moves them, carry no dates, and treat CI as the live authority between updates.
- Attach a linked issue to every `// TODO(#issue)`.

## Concurrency

- **Never hold a lock across an `.await`** — scope guards before awaiting. Test-only exception: let the shared global test lock span awaits, with `#[expect(await_holding_lock)]` + written reason (`MASKING_TEST_LOCK` precedent).
- Use **atomics** for simple counters/flags (not `Mutex<bool>`); document the `Ordering` choice.
- Use a **`watch` channel** for subscription-change signaling (WS-layer precedent).
- Share client state via `Arc` (never `Rc`); treat HTTP-client clones as cheap (Arc internals — the manual `Clone` impl in `client.rs` is a refcount bump, never a secret copy).

## Logging & stdio discipline

- Treat **stdout as protocol, stderr as decoration** on stdio transport — three incidents proved stderr emitters client-fatal or client-polluting (rmcp response-error warns 2026-10-31; client retry warns 2026-11-03; WS escalation replaced Cline's server description the same day).
- Install the **class-closed default filter**: stdio → `info,rmcp=error,<crate_scope>=error,<crate_scope>::bootstrap::logging=info`, where `<crate_scope>` is derived from `CARGO_PKG_NAME` (dashes → underscores; `single_tenant_crypto_exchange_mcp_server` in this build) — a crate-wide error floor, only the banner stays. Other transports → plain `info`. Honor an explicit `RUST_LOG` verbatim.
- **Close the class, not the instance:** when adding a warn/error path, demote it at the emitter too (transport-aware macros precedent) even though the crate floor already silences it — a leaked emitter fails the process e2e's **banner-only stderr invariant** (`tests/process_stdio_tests.rs`).

## Toolchain

- Keep the toolchain pinned in `rust-toolchain.toml` (read the file for the current version); advance ONLY via the CONTRIBUTING promotion ritual.
- Treat `cargo clippy --all-features --all-targets -- -D warnings` as a hard gate.
- Keep `cargo fmt --check` clean — style_edition 2024, max_width 120, Unix newlines. Line endings are LF everywhere (`.ps1` is the sole CRLF exception), enforced in five layers: `.gitattributes`, rustfmt's `newline_style`, `.editorconfig`, the CI `line-endings` job, and `scripts/configure_git_local.sh` (run it once per clone).

## Supply chain

- Keep `deny.toml` banning `native-tls` and `tokio-native-tls` (TLS unified on rustls). Pin duplicate-version skips to exact versions with written reasons — never blanket allows; a version bump must re-warn (tripwire preserved).
- On every dep bump: run `scripts/analyze_licenses.{sh,ps1}` (the one-command, one-basis license figure source), update the license table, run deny + gates, commit `Cargo.lock` immediately.
- Add a new direct dep only when it is already in the lock file (zero graph delta) or after full review with a license-table update.

## Community skills caveat

- Treat third-party skills (`rust-mcp-server-generator`, `websocket-engineer`) as upstream-following (per-machine junctions; `npx skills update` refreshes them) — never edit them in place.
- When their templates contradict these rules (the generator targets rmcp 0.8, `anyhow`, an unscoped `tracing_subscriber` on stdio — the incident class), let the `exchange-mcp-server-*` skills win. In THIS repo, always.

## Pairs with

- `exchange-mcp-server-security` — the error taxonomy (in-band vs `-32602`), stdio logging class-closure, and transport-guard rules it leans on.
- `exchange-mcp-server-testing` — the ship-with checklist that mechanically enforces these rules.