# TokenSpot API-compatible Crypto Exchange MCP Server — Agent Instructions

General project-wide instructions for every AI coding agent working in this repository.
Specialized workflows live in the project skills (`.agents/skills/`: the `exchange-mcp-server-*`
governance skills and the chain-standard `address-verification-*` family) — this file
never duplicates them; consult the relevant skill before its task.

## Overview

- Rust MCP server (rmcp 3.x, edition 2024, MSRV 1.89) built on the TokenSpot exchange API
  (fully compatible) and designed to become exchange-agnostic — the dialect's constants are
  isolated in `src/exchange/` behind a strict `EXCHANGE` selector: 40 tools, 6 prompts, MCP
  resources + templates, argument completions, and a background WebSocket market-data cache.
- Transports: stdio (default) and HTTP (feature `transport-http`). The crate is
  `publish = false` — never publish it.
- Founding principle: **client's funds first** — every protocol and code decision here
  traces back to it (see CONTRIBUTING → Security architecture).

## Architecture

- `src/bootstrap/` — process entry: transport-aware logging, signals, transport dispatch,
  HTTP guards (bearer token, Origin/Host allowlists).
- `src/client.rs` — `TokenSpotClient`: HMAC-SHA256 signing (≥32-byte secret floor),
  clamped-backoff retries, terminal-error annotations, zeroizing `Secret`.
- `src/exchange/` — the dialect's constants (endpoints, env names with the legacy-alias
  compat reader, auth-header names, resource URIs, tool names, URLs) and the strict
  `EXCHANGE` selector — the single source of truth for every exchange-specific literal.
- `src/mcp_tools/` — the 40 tool handlers (`#[tool]` + `tool_call!` macros), 28 strict
  param structs, completions (MarketsCache + rate limiter).
- `src/mcp_resources/` · `src/mcp_prompts/` — resources/templates with the path-traversal
  guard; 6 prompt builders incl. embedded-resource variants.
- `src/types/` — lenient response structs (tolerant id/count/decimal visitors) + enums.
- `src/utils/` — validators, address/PII maskers, in-band error mapping, `Json<T>` wrapper.
- `src/ws/` — background WS client (auto-reconnect, pong-verified liveness) + shared cache.
- Per-file detail: CONTRIBUTING → Architecture.

## Development Guidelines

- Build with `cargo build --release --all-features` (the HTTP transport is feature-gated).
- Use the toolchain pinned in `rust-toolchain.toml`; advance it ONLY via the promotion
  ritual in CONTRIBUTING → Toolchains.
- Keep the gates green on every change: `cargo test --all-features`,
  `cargo clippy --all-features --all-targets -- -D warnings`, `cargo fmt --check`; CI
  additionally enforces a 90% line-coverage floor.
- Use LF line endings (`.ps1` is the sole CRLF exception); after cloning run
  `sh scripts/configure_git_local.sh` once.
- Keep docs carrying current gate truth, never timestamps — bump counts and figures in
  the same commit that moves them.
- Commit as `type(scope): summary`; the message carries the why.
- Prefer small, focused changes; avoid new dependencies (the supply chain is audited;
  `deny.toml` bans native-tls).

## Coding Standards

- Follow `exchange-mcp-server-conventions` for visibility, macros, error handling, serde strictness,
  naming, concurrency, and stdio logging.
- Use the existing single points of truth (`utils::validators`, the maskers, `tool_call!`)
  — extend them rather than adding parallel ones.
- Return exchange failures as in-band tool errors (`Json::Error`) the LLM can read; keep
  input validation a `-32602` protocol error.

## Testing

- Consult `exchange-mcp-server-testing` before writing any test, fixture, or fuzz target — it owns
  the mock-upstream harness, naming rules, ship-with checklist, and env-var rules.
- Land every fix with its regression test; never consider a task complete while the
  relevant checks fail.

## Available Skills

Use the following skills when relevant — always consult the relevant skill before
performing its specialized task:

- `address-verification-btc`: Bitcoin address verification — the four address families,
  checksum-family binding, mainnet-only rules, vectors, and reject messages.
- `address-verification-core`: shared primitives — base58check, bech32/bech32m,
  keccak-256, the constants registry, and source discipline.
- `address-verification-evm`: Ethereum/BSC address verification — EIP-55 and
  uniform-case semantics.
- `address-verification-tron`: TRON address verification — base58check `0x41`, the
  `T`-form, and the hex-form rejection.
- `exchange-mcp-server-conventions`: house Rust rules — before writing or reviewing any code here.
- `exchange-mcp-server-security`: masking, destructive-tool guards, transport guards — before
  touching tools, masks, validators, prompts, or transport code.
- `exchange-mcp-server-testing`: harnesses and requirements — before writing tests/fixtures/fuzz.
- `exchange-mcp-server-upstream-drift`: wire-vs-docs discipline — before changing fixtures or
  lenient deserializers, or running any live probe.

Skills live in `.agents/skills/` (per-IDE symlinks may point here — per-machine wiring).
Community skills may also be installed locally; on conflict, the `exchange-mcp-server-*` skills win.

## General Rules

- Read the existing code before changing it; do not assume undocumented behavior.
- Do not modify unrelated files; follow the established architecture.
- Explain significant implementation decisions in comments — the why, dateless and generic.
- **Never invoke destructive tools against the live exchange** (`place_order`,
  `create_withdrawal`, `create_code`, `deposit_code`, `cancel_order`, `cancel_all`,
  `cancel_code`, `create_deposit_address`) — live probes are
  read-only (`get_*` tools + `ws_status`).
- Never log, echo, or commit API secrets; `.env` holds real credentials.
- Ask for clarification when requirements are ambiguous.
