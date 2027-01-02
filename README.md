# TokenSpot API-compatible Crypto Exchange MCP Server

[![CI](https://github.com/kyrgyzfurry/single-tenant-crypto-exchange-mcp-server/actions/workflows/ci.yml/badge.svg)](https://github.com/kyrgyzfurry/single-tenant-crypto-exchange-mcp-server/actions/workflows/ci.yml) [![Fuzz Smoke Test](https://github.com/kyrgyzfurry/single-tenant-crypto-exchange-mcp-server/actions/workflows/fuzz.yml/badge.svg?event=status)](https://github.com/kyrgyzfurry/single-tenant-crypto-exchange-mcp-server/actions/workflows/fuzz.yml) [![Release](https://img.shields.io/github/v/release/kyrgyzfurry/single-tenant-crypto-exchange-mcp-server)](https://github.com/kyrgyzfurry/single-tenant-crypto-exchange-mcp-server/releases) [![Rust](https://img.shields.io/badge/rust-1.89%2B-blue)](https://www.rust-lang.org) [![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

An MCP (Model Context Protocol) server built on the [TokenSpot](https://tokenspot.com) exchange API — fully compatible with it — and designed to become **exchange-agnostic**: every exchange-specific constant (endpoints, header names, URLs, environment-variable names, cross-referenced tool names and resource URIs) is isolated in one module (`src/exchange/`) behind a reserved `EXCHANGE` selector, so further exchanges can be supported without forking the tool surface. Exposes 40 tools, MCP resources, prompts, and argument completions via stdio or HTTP transports.

> ⚠️ **Disclaimer**: This project is **not affiliated with or endorsed by** TokenSpot. You are solely responsible for all trades, withdrawals, and other actions executed through this server. See the [full legal disclaimer](#legal-disclaimer) below.

## Features

- **40 tools** — public market data, account management, spot trading, deposits, withdrawals, TokenSpot codes, and WebSocket stream management
- **MCP resources** — server status, market list, supported currencies, blockchains, trade feeds, and cached orderbook/kline data
- **Real-time WebSocket** — background WS client for ticker, orderbook, kline, and trade streaming with auto-reconnect and pong-verified liveness detection (a connection with no inbound frames for two idle windows — i.e. an unanswered liveness ping — is declared dead and reconnected), plus stdio-quiet logging: reconnect chatter — including the sustained-failure escalation line — stays off stderr entirely on stdio; the reconnect streak is exposed in-band via `tokenspot_ws_status`
- **Prompt templates** — 6 pre-built prompts fully compliant with the [MCP 2026-07-28 server/prompts spec](https://modelcontextprotocol.io/specification/2026-07-28/server/prompts), with System+User message separation, Assistant-role few-shot exemplars demonstrating confirm-before-execute safety patterns for destructive operations (place_order, withdraw, cancel_order), input validation on all prompt arguments per the spec's MUST/SHOULD requirements, and `-32602` error codes for invalid inputs; `portfolio_review` and `trading_analysis` additionally inline live data as embedded resources — one point-in-time snapshot replacing sequential tool calls (portfolio: balances, recent trades, open orders; trading: the pair's market entry via the shared 60 s markets cache, klines, depth, recent trades), with automatic fallback to text instructions when the data is unavailable
- **Security hardened** — compliant with the [SlowMist MCP Security Checklist](https://github.com/slowmist/MCP-Security-Checklist) and PCI-DSS (first6...last4 for fiat/bank data): prompt injection defense (system prompt protection), sensitive data filtering (private keys/seed phrases/API secrets), address masking for wallet operations (3 strategies: crypto `first4...last3`, fiat `first6...last4`, codes `first5`+same-length `*`), PII masking for identity data (emails, nicknames, API-key labels, IP allowlists, code client IDs — `EXCHANGE_MASK_PII`, docs-audited field set), **masked-output disclosure** (every tool that masks names its flag in the description; the server `instructions` state the policy; each affected response carries a `masking_note` field telling the assistant why values are abbreviated, that hidden characters must never be reconstructed, and which restart-time env var restores full values), input validation on all tool and prompt arguments, URI path traversal guard, secret zeroization on drop, HMAC credential signing with key entropy validation (≥32 bytes, rejects weak keys), no hardcoded credentials or addresses
- **Argument completions** — symbol, kline period, and currency autocomplete; input-validated and rate-limited (30 req/min) per the spec's security requirements
- **Dual transport** — stdio (default) or HTTP with configurable bind address
- **HMAC authentication** — secure API signing with configurable receive window, key entropy enforcement (rejects keys < 256 bits), and secret zeroization
- **Type-safe params** — typed enums with full serde round-trip coverage for all API status values
- **Resilience** — exponential backoff retry with configurable `EXCHANGE_MAX_RETRIES` (default 2, range 0–10), handles HTTP 5xx and 429 rate limits
- **Exchange-agnostic by design** — built on TokenSpot's API and fully compatible with it today; the dialect's constants are isolated in `src/exchange/` behind the reserved [`EXCHANGE`](#environment-variables) selector, so supporting further exchanges is a matter of adding a dialect, not forking the tool surface — tracked in [#1](https://github.com/kyrgyzfurry/single-tenant-crypto-exchange-mcp-server/issues/1)

## Prerequisites

- **Rust 1.89+** (2024 edition — MSRV raised from 1.88 on 2026-10-26 to unblock held-back transitive updates) — the development toolchain is pinned to **1.99** via `rust-toolchain.toml` (rustup auto-installs it inside this checkout; promoted from 1.96 and verified compiling and testing on Rust 1.99.1, 2026-10-26). To evaluate a newer Rust, use the promotion ritual in [CONTRIBUTING.md](CONTRIBUTING.md) → Toolchains
- **TokenSpot API credentials** — [create an API key here](https://tokenspot.com/settings/api); the exchange shows two values, **API UID** and **API Key Secret**, which map to `EXCHANGE_API_UID` and `EXCHANGE_API_KEY_SECRET`

## Setup

### Option A — prebuilt binary (recommended)

Download the archive for your platform from [Releases](https://github.com/kyrgyzfurry/single-tenant-crypto-exchange-mcp-server/releases) — Linux x86_64 (`.tar.gz`) or Windows x86_64 (`.zip`) — verify it against the published `SHA256SUMS`, and unpack it. Each archive carries the binary together with `README.md`, `LICENSE`, and `NOTICE`; the binaries are built with the HTTP transport feature enabled and are **unsigned**, so the checksum is the verification.

```bash
# Linux x86_64 — download, verify, unpack (replace v1.1.0 with the latest release tag)
curl -LO https://github.com/kyrgyzfurry/single-tenant-crypto-exchange-mcp-server/releases/download/v1.1.0/single-tenant-crypto-exchange-mcp-server-v1.1.0-x86_64-unknown-linux-gnu.tar.gz -LO https://github.com/kyrgyzfurry/single-tenant-crypto-exchange-mcp-server/releases/download/v1.1.0/SHA256SUMS
sha256sum -c SHA256SUMS --ignore-missing && tar -xzf single-tenant-crypto-exchange-mcp-server-v1.1.0-x86_64-unknown-linux-gnu.tar.gz
```

```powershell
# Windows x86_64 — download both files, verify (prints True on a match), then unpack with 7-Zip or Explorer
(Get-FileHash .\single-tenant-crypto-exchange-mcp-server-v1.1.0-x86_64-pc-windows-msvc.zip).Hash -eq ((Select-String 'windows-msvc.zip' SHA256SUMS).Line.Substring(0, 64))
```

(`--ignore-missing` is needed because `SHA256SUMS` lists both platforms and you downloaded one.)

The binary reads its configuration from environment variables (next section) — copy `.env.example` next to it as `.env`, or set the variables in your MCP client's config.

### Option B — build from source

```bash
git clone https://github.com/kyrgyzfurry/single-tenant-crypto-exchange-mcp-server.git
cd single-tenant-crypto-exchange-mcp-server
cp .env.example .env

# Edit .env with your API credentials
# EXCHANGE_API_UID=your-api-uid
# EXCHANGE_API_KEY_SECRET=your-api-key-secret

# Build release binary
# NOTE: the default build is stdio-only. Add --all-features if you plan to
# use TRANSPORT=http (the HTTP transport is feature-gated behind transport-http).
cargo build --release --all-features
```

### Option C — `cargo install` from the repository

The crate is not published to crates.io; install a tagged build straight from git:

```bash
cargo install --git https://github.com/kyrgyzfurry/single-tenant-crypto-exchange-mcp-server.git --tag v1.1.0 --locked
# (default features: stdio only — add --features transport-http for the HTTP transport)
```

### Environment Variables

Grouped by concern. Every `EXCHANGE_*` name below also accepts its legacy alias — see *Legacy aliases* under the tables.

#### Credentials (private tools)

| Variable | Required | Default | Description |
|---|---|---|---|
| `EXCHANGE_API_UID` | Yes* | — | Your TokenSpot **API UID** — shown as "API UID" when you create an API key ([settings](https://tokenspot.com/settings/api)). Sent as the `TS-API-API-KEY` header, used in the request signature, and passed as the `uid` query parameter. |
| `EXCHANGE_API_KEY_SECRET` | Yes* | — | Your TokenSpot **API Key Secret** (shown on the same page; must be ≥32 bytes for HMAC security) — the HMAC-SHA256 signing key |

#### Connection & dialect

| Variable | Required | Default | Description |
|---|---|---|---|
| `EXCHANGE` | No | `tokenspot` | Exchange dialect selector. Reserved: `tokenspot` is the only valid value in this build; any other value (wrong case, empty, unknown) is a startup error. |
| `EXCHANGE_BASE_URL` | No | `https://api.tokenspot.com/api/v1` | REST API base-URL override (advanced — reverse proxies, gateways, local mock upstreams). The WebSocket endpoint has its own `EXCHANGE_WS_URL`. |
| `EXCHANGE_RECV_WINDOW` | No | `100000` | HMAC receive window in ms (1000–600000) |
| `EXCHANGE_MAX_RETRIES` | No | `2` | Max retry attempts for transient HTTP failures (0–10). Exponential backoff (500 ms base) with the per-attempt sleep capped at 16 s |

#### Security — masking & withdrawal guards

| Variable | Required | Default | Description |
|---|---|---|---|
| `EXCHANGE_MASK_ADDRESSES` | No | `true` | Mask crypto addresses/txIDs (first4...last3) and fiat/bank data (first6...last4 per PCI-DSS). Set to `false` to disable. |
| `EXCHANGE_MASK_CODES` | No | `true` | TokenSpot-code handling, independent of address masking. While enabled (default), `create_code` **refuses to run** — the generated code would be irrecoverable. Set to `false` (restart) to enable code creation for OTC-style flows (codes then return in full; reads were always verbatim; addresses stay masked). |
| `EXCHANGE_MASK_PII` | No | `true` | Mask personal data in tool responses: account email (`u***@***.tld`), nickname and API-key label (`F***`), TokenSpot-code `client_id` (`63...27`), and the API-key IP allowlist (`***/24` — prefix lengths preserved, client IPs hidden). Independent of `EXCHANGE_MASK_ADDRESSES`; same exact-`false` opt-out semantics. Field set verified against api-docs.tokenspot.com (2026-10-27). |
| `EXCHANGE_ALLOW_BURN_ADDRESS` | No | `false` | Exact `true` (any case) permits withdrawals to the TRON burn address — the canonical sample address (see *Sample address convention*). Every other value, including typos, keeps the safeguard on. Set only if you intentionally burn tokens through this server: funds sent to that address are permanently destroyed. |
| `EXCHANGE_VALIDATE_ADDRESSES` | No | `true` | Chain-aware checksum validation for withdrawal addresses (Bitcoin base58check + bech32/bech32m, EVM EIP-55, TRON base58check). Set to the exact word `false` (restart) to disable — the documented scenario is a legitimate new address format the validator does not know yet (a future witness version, a new chain's format); known chains then fall back to generic shape checks. Near-misses like `0`, `no`, or `off` keep validation ON. The burn-address guard and dead-chain (bnb1…) rejection are NOT affected by this flag. |

#### WebSocket market data (public — no credentials)

| Variable | Required | Default | Description |
|---|---|---|---|
| `EXCHANGE_WS_URL` | No | `wss://ws.tokenspot.com` | WebSocket endpoint |
| `EXCHANGE_WS_STREAMS` | No | `ext_markets` | Comma-separated default WS streams |

#### Transports

| Variable | Required | Default | Description |
|---|---|---|---|
| `TRANSPORT` | No | `stdio` | Transport mode: `stdio` or `http` |
| `BIND_ADDR` | No | `127.0.0.1:3000` | HTTP bind address (when `TRANSPORT=http`) |
| `EXCHANGE_HTTP_MAX_CONNECTIONS` | No | `64` | Max concurrent HTTP connections (HTTP transport only, 1–1024). New connections beyond the cap are dropped with a server-side warning; established connections are never affected. |
| `EXCHANGE_HTTP_TOKEN` | No | unset | Bearer-token auth for the HTTP transport. When set (≥32 bytes), every request requires `Authorization: Bearer <token>` (401 on failure). When unset: loopback serves unauthenticated; **non-loopback binds refuse to start**. |
| `EXCHANGE_ALLOWED_ORIGINS` | No | loopback triple | Origin allowlist (DNS-rebinding defense). Default: `http://localhost:*`, `http://127.0.0.1:*`, `http://[::1]:*`. Set to override (comma-separated RFC 6454 origins, scheme required). Empty = startup error (no disable). |

#### Logging

| Variable | Required | Default | Description |
|---|---|---|---|
| `RUST_LOG` | No | `info` (stdio-scoped) | Tracing filter (EnvFilter syntax) — see [Logging](#logging). **Default is transport-aware**: stdio → `info,rmcp=error,single_tenant_crypto_exchange_mcp_server=error,single_tenant_crypto_exchange_mcp_server::bootstrap::logging=info` (silences the rmcp SDK's response-error warns and every warn/error from this crate — all stderr-fatal to stdio MCP clients, all duplicated in-band where the model sees them — while keeping the startup banner); http → `info`. An explicitly-set value wins verbatim. |

**Legacy aliases.** Every `EXCHANGE_*` variable in the tables above is **also accepted under its legacy `TOKENSPOT_*` name** (`TOKENSPOT_API_KEY_UID` and the older `TOKENSPOT_API_KEY` both map to `EXCHANGE_API_UID`; `TOKENSPOT_API_SECRET` → `EXCHANGE_API_KEY_SECRET`; `TOKENSPOT_MASK_ADDRESSES`, …) — deprecated, removed in 2.0.0. A legacy name is used only when the `EXCHANGE_*` name is **unset**; when both are set the `EXCHANGE_*` name wins. An intentionally *empty* `EXCHANGE_*` value is honored (never treated as "unset"), so the fail-loud rules (`EXCHANGE_ALLOWED_ORIGINS=`, `EXCHANGE_HTTP_TOKEN=`) keep their meaning. A legacy name taking effect logs a deprecation notice — `warn` on the HTTP transport, `debug` on stdio. An existing MCP client config that still carries the old names keeps working unchanged.

*Public tools and WebSocket market-data streams work without credentials (the WS API is unauthenticated per the official docs). Private tools (trading, account, deposits, withdrawals, codes) require both.

A ready-to-adapt client configuration with every env var laconically commented lives in [`mcp-config.example.yaml`](mcp-config.example.yaml).

### Transport Configuration

**Stdio** (default — for MCP clients like Cursor, Claude Desktop):
```bash
TRANSPORT=stdio cargo run --release
```

**HTTP** (for web-based clients):
```bash
TRANSPORT=http BIND_ADDR=127.0.0.1:3000 cargo run --release
```

Concurrent HTTP connections are capped as a safety valve (default 64, configurable via `EXCHANGE_HTTP_MAX_CONNECTIONS`, range 1–1024). New connections beyond the cap are dropped with a server-side warning; established connections are never affected. Transient TCP accept errors are logged and skipped rather than terminating the server.

Upstream API calls are tuned with fixed constants (documented in `src/client.rs::build_http_client`): 30 s request timeout, 10 s connect timeout, connection pool of 2 keep-alive lanes per host with 90 s idle retirement. One shared pool serves the whole process — these are intentionally not environment-configurable; revisit only for multi-tenant deployments.

Clients negotiating the MCP **2026-07-28** protocol version are served statelessly (each request independent, no session affinity); older-version clients keep full sessions with `Mcp-Session-Id` handling. Both paths are covered by in-process integration tests.

Version-negotiation details (SDK design, pinned by those tests): `initialize` **echoes the client's requested legacy version when the SDK supports it** (e.g. `2025-06-18` → `2025-06-18`), and falls back to the newest legacy version (**2025-11-25**) when the client names the stateless-core `2026-07-28` — which has no initialize handshake; stateless routing happens per-request instead — or an unknown version. The sanctioned contributor pattern for telemetry on this path lives in [CONTRIBUTING.md](CONTRIBUTING.md).

### Logging

**Default filter — transport-aware, and an explicit `RUST_LOG` always wins verbatim.** With `RUST_LOG` unset (or unparseable), a stdio server installs `info,rmcp=error,single_tenant_crypto_exchange_mcp_server=error,single_tenant_crypto_exchange_mcp_server::bootstrap::logging=info` and an HTTP server installs plain `info`. The stdio scopes exist because some MCP clients (Cursor, Cline, Claude Desktop) treat any stderr line as a fatal server error, blank their tool/resource/prompt lists on it, or display it in their UI. THREE incidents proved the emitters can appear anywhere — so the scope is a **class closure**, not an instance list — and every silenced line was a *duplicate*; none carried information the client lacks:

1. **`rmcp=error`** — the SDK logs every JSON-RPC error response at `warn` (`response error id=6 error=ErrorData { code: -32602, … }`), *including deliberate, healthy errors* such as a `-32602` validation rejection (2026-10-31 incident). The error itself still reaches the client as the JSON-RPC response over stdout.
2. **`single_tenant_crypto_exchange_mcp_server=error` (crate floor)** — subsumes the 2026-11-03 retry-warn instance (`client` module: not-found probes blanked the lists; the terminal error is ALSO returned in-band with the same annotation baked into the tool-error message) AND the same-day WS escalation instance (during a scheduled-upstream outage, Cline replaced the server *description* with the `WebSocket reconnect failing repeatedly` lines; the streak was already in-band via `tokenspot_ws_status`) — and every future emitter: any `warn`/`error` anywhere in this crate is silenced on stdio by default.
3. **`single_tenant_crypto_exchange_mcp_server::bootstrap::logging=info`** — re-allows the one intentional stderr line on stdio: the startup banner.

Note this also silences the client's startup config warns (missing credentials, invalid `EXCHANGE_RECV_WINDOW`) on stdio — those states surface functionally via the info banner, in-band `auth_required` errors, and the fallback behavior; use an explicit `RUST_LOG=warn` or the HTTP transport when you want them on stderr.

Non-WebSocket logs always go to stderr in both transport modes. WebSocket reconnection noise — both the error lines (connection resets, timeouts, stream errors) and the informational lifecycle lines (connecting/connected/closed/reconnecting/liveness pings) — is demoted to `debug` in stdio mode, suppressed by default with the standard `RUST_LOG=info`-level default. A sustained failure still surfaces — on the HTTP transport as one `warn!` after 3 consecutive failed connects (again every 10th); on stdio that escalation line is demoted to `debug` too (2026-11-03 incident: the client displayed it in place of the server description), with the live streak always visible in-band via `tokenspot_ws_status` → `consecutive_failures`. A passive rate monitor tracks WS message throughput and warns at >1000 msgs/s (no messages are ever dropped).

To silence routine chatter entirely — recommended when the MCP client displays the server's stderr in its UI (e.g. Cline's server panel), where even the regular `INFO Reconnecting WS…` lines clutter the view — set `RUST_LOG=warn` (genuine failures still surface; add `,rmcp=error` to also suppress the SDK's response-error duplicates):

```bash
RUST_LOG=warn,rmcp=error cargo run --release
```

To see WS reconnect details instead:

```bash
RUST_LOG=single_tenant_crypto_exchange_mcp_server::ws=debug cargo run --release
```

To quiet API retry warnings instead: a failed upstream call logs one `WARN` per retry plus a terminal `Request failed` (up to `EXCHANGE_MAX_RETRIES + 1` lines, each tagged with the correlation id that also reaches the model in the in-band tool error — you only lose the stderr copy):

```bash
RUST_LOG=info,single_tenant_crypto_exchange_mcp_server::client=error cargo run --release
```

> **Stdio transport note**: Some MCP clients (including Cursor/Cline) interpret any stderr output as a server crash. Two mechanisms keep stdio stderr clean by default: this crate's own WS logging is demoted to `debug`, and the `rmcp=error` scope in the default filter silences the SDK's warn-level response logging (both are pinned by process-level tests — `stdio_server_process_speaks_jsonrpc_and_exits_on_eof`'s siblings in `process_stdio_tests.rs`).

## Tool Listing

### Public Market Data (no auth required)

| Tool | Description |
|---|---|
| `tokenspot_get_markets` | List all trading pairs |
| `tokenspot_get_depth` | Get order book depth |
| `tokenspot_get_kline` | Get candlestick/kline data |
| `tokenspot_get_kline_pending` | Get kline with pending trades |
| `tokenspot_get_market_trades` | Get recent market trades |
| `tokenspot_get_assets` | List supported assets |
| `tokenspot_get_asset_info` | Get asset details by ID |
| `tokenspot_get_blockchains` | List supported blockchains |
| `tokenspot_get_withdraw_fees` | Get crypto withdrawal fees |
| `tokenspot_get_server_time` | Get server timestamp |
| `tokenspot_get_client_ip` | Get your client IP address |

### Account (auth required)

| Tool | Description |
|---|---|
| `tokenspot_get_account_info` | Get account info and balances |
| `tokenspot_get_api_key_info` | Get API key details |
| `tokenspot_get_balance_list` | Get all wallet balances |
| `tokenspot_get_balance` | Get balance for a currency |
| `tokenspot_get_fiat_methods` | Get fiat deposit/withdraw methods |

### Trading (auth required)

| Tool | Description | Destructive |
|---|---|---|
| `tokenspot_get_my_trades` | Get personal trade history | No |
| `tokenspot_place_order` | Place a new order | Yes |
| `tokenspot_get_order_info` | Get order details | No |
| `tokenspot_cancel_order` | Cancel an open order | Yes |
| `tokenspot_cancel_all_orders` | Cancel all matching orders | Yes |
| `tokenspot_get_order_history` | Get order history | No |

### Deposits (auth required)

| Tool | Description | Destructive |
|---|---|---|
| `tokenspot_create_deposit_address` | Generate a deposit address | No* |
| `tokenspot_get_deposit_address` | Get address by ID | No |
| `tokenspot_get_deposit_addresses` | List all deposit addresses | No |
| `tokenspot_get_active_address` | Get most recent address | No |
| `tokenspot_get_deposit_history` | Get deposit history | No |
| `tokenspot_get_deposit_info` | Get deposit by ID or txid | No |

### Withdrawals (auth required)

| Tool | Description | Destructive |
|---|---|---|
| `tokenspot_create_withdrawal` | Submit a withdrawal | Yes |
| `tokenspot_get_withdrawal_info` | Get withdrawal details | No |
| `tokenspot_get_withdrawal_history` | Get withdrawal history | No |

### TokenSpot Codes (auth required)

| Tool | Description | Destructive |
|---|---|---|
| `tokenspot_create_code` | Create a TokenSpot code (refuses while code masking is enabled) | Yes |
| `tokenspot_deposit_code` | Redeem a TokenSpot code | Yes |
| `tokenspot_get_code_details` | Get code details by ID | No |
| `tokenspot_get_code_fees` | Get code fees | No |
| `tokenspot_get_code_history` | Get code history | No |
| `tokenspot_cancel_code` | Cancel a code | Yes |

### WebSocket (no auth required — the WS API is public)

| Tool | Description | Destructive |
|---|---|---|
| `tokenspot_ws_status` | Get WS connection status, connect-failure streak, and cache counts | No |
| `tokenspot_ws_subscribe` | Subscribe to real-time data streams (triggers reconnect) | No |
| `tokenspot_ws_unsubscribe` | Unsubscribe from streams (triggers reconnect) | No |

## API Type Inconsistencies

The TokenSpot REST API documentation at [api-docs.tokenspot.com](https://api-docs.tokenspot.com/) describes integer types for several fields, but the live API returns hex strings (e.g., `"B1C5F3FFA1B23C"`) for the same fields. The table below records each discrepancy — the live form, and the type this MCP server uses for it (the *Server type* column: what the tool outputs and params actually carry, pinned by the test suite).

### Known API Inconsistencies

| Struct | Field | API Docs Type | Live API Type | Server type | Affected Endpoints |
|--------|-------|---------------|---------------|-------------|--------------------|
| `MarketTrade` | `id` | `number` (e.g., `1`) | `string` (e.g., `"5F471E..."`) | `String` — opaque, verbatim (`id_string_from_number_or_string`; a JSON number stringifies) | `GET /spot/market_trades` |
| `MyTrade` | `order_id` | `number` (e.g., `1`) | `string` (e.g., `"B1C5F3..."`) | `String` — opaque, verbatim (same visitor) | `GET /spot/my_trades` |
| `Order` | `volume`, `price` | `number` (the docs' place-order example) | `string` | `String` — number or string accepted, verbatim (same visitor) | `POST /spot/order`, `GET /spot/order_history`, `GET /spot/order_info` |
| `Order` | `avg_price` | `number` (the docs' example) | `string` | `DecimalNumber` — number or numeric string; serialized as a string | the same three endpoints |
| `Order` | `trades_count` | `number` (e.g., `0`) | `string` (e.g., `"1.0"`) | `i64` — `count_from_number_or_string` (number, float, or decimal string; rounded) | `GET /spot/order_history`, `GET /spot/order_info`, `POST /spot/order`, `POST /spot/cancel_order`, `POST /spot/cancel_all` — all live-verified |
| `DepositAddress` | `id` | `number` (e.g., `1111`) | **hex string** (e.g., `"DEADBEEF000001"` — synthetic example) | `String` — opaque, verbatim, never base-converted; accepted verbatim by the by-id tool too (see *Large IDs are strings* below) | `GET /deposit_address/history`, `GET /deposit_address/info`, `GET /deposit_address/last`, `POST /deposit_address/create` |
| `DepositAddress` | `currency` | `string` | create echoes the **chain-qualified** form (e.g., `"usdt-tron"` — observed 2026-06-05, not re-verified since); `/history` and `/last` return the plain currency (`"usdt"`); **`/info` returns no `currency` field at all** (live-confirmed on both chains) | `Option<String>` — `#[serde(default)]` absorbs `/info`'s absence | `POST /deposit_address/create` vs `GET /deposit_address/history`, `GET /deposit_address/last`, `GET /deposit_address/info` |
| `Deposit` | `confirmations` | `string` \| `null` | `number` (e.g., `82240449`) | `Option<String>` — `opt_string_from_number_or_string` (null, string, or number → stringified) | `GET /deposit/history`, `GET /deposit/info` |
| `Deposit` | `block_number` | `string` \| `null` | `number` (e.g., `82805402`) | `Option<String>` — same visitor | `GET /deposit/history`, `GET /deposit/info` |
| `Withdrawal` | `block_number` | `string` \| `null` | `number` (e.g., `82805402`) | `Option<String>` — same visitor | `GET /withdraw/history`, `GET /withdraw/info` |
| `Withdrawal` | `amount` (param of `POST /withdraw`) | docs: the withdrawal amount | **param is NET-to-recipient: the exchange records `amount = requested + fee` and debits that total** (live 2026-12-03: requested `3053` on tron → recorded `3055.0`, fee `2.0`; corroborated by the 2026-11-12 withdrawal recorded `3062.0` with fee `2.0`) — to spend X total incl. fee, request `X − fee` | forwarded verbatim (`query_param_val`); the response's `amount` is the exchange-recorded total (`String`) | `POST /withdraw` |
| `Market` | `price_precision`, `volume_precision` | not documented | **present on the live wire** (observed 2026-11-03 alongside the documented fields) | dropped — the lenient struct (the implicit firewall); model only if a consumer needs them | `GET /markets` |
| `Kline` | `limit` (param) | `number` (max 1000) | **ignored** — exactly 100 candles regardless of `limit` (verified 2026-09-11 with and without `time_from`; re-confirmed since with `limit=5`, `period=1440`) | forwarded as given (`query_param_i64`); the tool description warns and points at `time_from`/`time_to` | `GET /spot/kline` |
| `Kline` | `close`, `high`, `low`, `open`, `volume` | `number` | `string` (live); `time` is a JSON number | `DecimalNumber` — number or numeric string accepted, serialized as a string; `time: i64` | `GET /spot/kline`, `GET /spot/kline_pending` |
| WS ticker stream | `{pair}.ticker` | documented message | **CONFIRMED LIVE — activity-gated** (2026-09-11): 0 messages on frozen `btcusdt` (last trade 15 h prior), ticker cache populated within ~2 min on an actively-trading pair. The stream emits only when the market trades. | parser pins the documented shape | WebSocket |
| WS kline stream | `{pair}-kline-{interval}` | documented message | **CONFIRMED LIVE — activity-gated** (2026-09-11): kline cache populated on an active market's 1-minute stream within ~2 min (incl. a minute boundary); silent earlier on frozen `btcusdt` — candles form only when trades occur. | parser pins the documented shape | WebSocket |
| WS trades stream | `ext_markets` → trades | documented message | **RARE-EVENT FEED — silent in normal conditions** (2026-09-17): a day-long debug capture (`RUST_LOG=…ws=debug`) received zero messages beyond the connection ack — the 2026-09-11 "cache 0, dropped 0" was accurate counters over an empty feed, not a shape mismatch. The docs confirm `ext_markets` is the single trades stream (`ext_markets.trades` key; all markets via the per-trade `market` field; the docs' own example trade is an exotic pair — consistent with its name: external-market executions are uncommon; their field table says `float` while the example sends strings, the usual docs drift, absorbed by the lenient deserializers). Parser/tests pin the documented shape and are retained for rare events; REST `get_market_trades` covers the need. | tolerant parsers (number-or-string fields) | WebSocket |

> **Note**: The API documentation is considered the source of truth for semantics (field names, required/optional status, descriptions), but where the live API consistently returns a different JSON type, this server uses the live API type to avoid deserialization failures at runtime. Each row was recorded against the live wire on the date it carries — the first rows during the 2026-06-05 end-to-end tests, later rows in subsequent sessions. The docs' declared types were read from the docs while they were published; the *Server type* column is pinned by the test suite, not by the docs.
> **Upstream inconsistency (observed):** one id returned by `/deposit_address/history` is refused by `/deposit_address/info` with the exchange's own `deposit.address.by.id.not.found.error` — a record the list still shows but the lookup denies. The server surfaces it in-band like any not-found; there is no client-side workaround.
> **Docs-example artifacts** (2026-09-11 re-read, deposit-address + auth sections): the docs' example `address` values are full explorer URLs (blockchair/polkascan links) while the live API returns bare addresses; example `id` values are 3–4 digits while live ids are hex strings; the auth spec says timestamps are in ms yet one docs example shows a 10-digit seconds value (the ms form is what works live — this server sends ms).
> **Docs-housekeeping** (2026-10-26 re-read): the docs site briefly carried a "(Deprecated)" duplicate market-trades chapter (observed in cached snapshots that day); the live page now documents the single `/spot/market_trades` endpoint this server calls — no action was needed.

### Large IDs are strings

`DepositAddress.id`, `MarketTrade.id`, `MyTrade.order_id` and pending-trade ids are opaque TokenSpot identifiers, emitted as JSON **strings** in their native wire form. Treat them as opaque: echo them back verbatim (the by-id tool params accept them as-is — including `tokenspot_get_deposit_address`, whose `id` is forwarded to the API exactly as issued, hex never converted) and never parse them as numbers — their numeric forms exceed float64 exactness (2⁵³ = 9,007,199,254,740,992), which JSON tooling silently corrupts. Count-like fields (`trades_count`) and catalog ids (`FiatMethod.id`) stay numeric.

### Pagination

All history endpoints (`get_market_trades`, `get_my_trades`, `get_order_history`, `get_code_history`, `get_deposit_history`, `get_withdrawal_history`) support optional pagination via the `pagination` parameter. When omitted, the API defaults to `limit=100` and `order_by=DESC`. Pagination fields:

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `limit` | `number` | `100` | Max records per page (max 1000) |
| `order_by` | `DESC` \| `ASC` | `DESC` | Sort order by creation time |
| `start_time` | `string` (ISO 8601) | — | Filter: records created after this time |
| `end_time` | `string` (ISO 8601) | — | Filter: records created before this time |
| `start_id` | `string` | — | Cursor-based pagination start ID |
| `end_id` | `string` | — | Cursor-based pagination end ID |

### Destructive Tools — Not Yet Tested End-to-End

The following tools perform destructive operations (place orders, cancel orders, create codes, submit withdrawals, etc.) and have **not** been tested against the live API:

| # | Tool | Description | Status |
|---|------|-------------|--------|
| 1 | `tokenspot_create_code` | Create a TokenSpot redeemable code | ⚠️ Untested |
| 2 | `tokenspot_deposit_code` | Redeem a TokenSpot code | ⚠️ Untested |
| 3 | `tokenspot_cancel_code` | Cancel an unused TokenSpot code | ⚠️ Untested |

> ⚠️ **Experimental**: The three untested tools above have not been verified against the live TokenSpot API. Their request/response types are based solely on the API documentation and may contain deserialization errors similar to those documented above. Use with caution — test with small amounts or on a sandbox account first.
>
> ✅ **The other 37 tools were verified end-to-end against the live API**: four destructive tools — `tokenspot_place_order`, `tokenspot_cancel_order`, `tokenspot_cancel_all_orders`, `tokenspot_create_withdrawal` — in November 2026 (order placement, cancellation by id, cancel-all, and a cryptocurrency withdrawal, through this server); 27 of them on 2026-06-05 (pre-release audit, 27/27 passing) — `get_server_time`, `get_markets`, `get_depth`, `get_kline`, `get_kline_pending`, `get_assets`, `get_asset_info`, `get_blockchains`, `get_client_ip`, `get_api_key_info`, `get_account_info`, `get_balance_list`, `get_balance`, `get_fiat_methods`, `get_withdraw_fees`, `get_code_fees`, `get_code_history`, `get_withdrawal_history`, `get_deposit_history`, `get_deposit_info`, `get_withdrawal_info`, `ws_status`, `get_market_trades`, `get_my_trades`, `get_order_history`, `get_deposit_addresses`, `get_active_address` — plus 2026-09-11 live sessions (via a native MCP client) re-verifying 11 of them across both transports **including the first private-tool call** (HMAC-signed `get_balance`), fully verifying `ws_subscribe`/`ws_unsubscribe` (happy-path set changes, empty-list `-32602`, non-subscribed-stream no-op with a cosmetic implied-action reporting nit, and cache retention across the forced reconnect), and verifying `create_deposit_address` (non-destructive mutating POST, usdt/tron — see the drift table's `DepositAddress.id` row; the opaque-string id output was live-verified the same day: 28 ids byte-identical across text/structured views). `create_withdrawal`'s *validation layer* was also exercised live the same day — a withdrawal attempt to the sample burn address was rejected pre-HTTP with `-32602` by the guard (see *Sample address convention*); its upstream request/response was verified live in November 2026. `tokenspot_get_deposit_address` joined the verified set only with its hex-id fix: before it, the tool's `id` parameter could not accept the ids the API issues, so no live lookup had ever succeeded (three ids across tron and ethereum now resolve through `/deposit_address/info`).

### Sample address convention (LLM safety)

`T9yD14Nj9j7xAB4dbGeiX9h8unkKHxuWwb` is a **sample address** — TRON's official burn (black-hole) address, used throughout this project's documentation, examples, and test fixtures precisely because it is public by design and funds sent to it are permanently destroyed. The EVM zero address `0x0000000000000000000000000000000000000000` (the canonical Solidity black-hole) is guarded by the same mechanism. Because both appear in documentation and code examples, a language model could "remember" them and fill them in as a withdrawal destination. **Every withdrawal must target an address the user explicitly provides in the current conversation — never one recalled from documentation or examples.** As defense in depth, the server rejects both addresses outright in `validate_withdrawal_address`, so a hallucinated sample address fails loudly at both the tool and prompt layers instead of burning funds. Genuine intentional burns belong in the exchange UI, not this server — unless the operator explicitly opts in with `EXCHANGE_ALLOW_BURN_ADDRESS=true` (exact `true`, any case; every other value — including typos — keeps the safeguard on). Future sample addresses on other chains join this same guard and the same single opt-in.

## Error Handling

This server complies with the [MCP specification](https://modelcontextprotocol.io/specification/2026-07-28/server/tools) and [JSON-RPC 2.0](https://www.jsonrpc.org/specification) for error reporting.

### Protocol Errors (JSON-RPC `-32602` Invalid Params)

All **input validation failures** return a JSON-RPC error with code `-32602` and a human-readable message describing exactly what's wrong and how to fix it:

| Failure | Error Message Example |
|---------|----------------------|
| Uppercase currency | `currency code must be lowercase per TokenSpot API convention. Got 'BTC', expected 'btc'` |
| Uppercase symbol | `symbol must be lowercase with no spaces, got: 'BTCUSD'` |
| Uppercase asset ID | `asset ID must be lowercase per TokenSpot API convention. Got 'BTC', expected 'btc'` |
| Invalid kline period | `invalid kline period: 42. Valid values (in minutes): 1, 5, 15, 30, 60, 120, 240, 360, 720, 1440 (daily), 4320, 10080 (weekly)` |
| Empty parameter | `currency cannot be empty` |
| Missing required param | `Either 'id' or 'txid' must be provided` |
| WS subscription limit | `Maximum subscriptions (50) exceeded` |
| Negative amount | `amount must be positive, got: -5` |
| Weak HMAC key | `Secret key too short: 12 bytes (minimum 32 bytes required)` |

These errors follow the MCP spec's guidance that input validation failures should provide **actionable feedback** so LLM clients can self-correct and retry.

### Tool Execution Failures (In-Band Results)

API-level failures (HTTP errors, TokenSpot API error responses, JSON parse errors, missing credentials) are returned as **in-band tool results** with `isError: true` — the MCP tools spec's recommended pattern — so LLM clients *see* the failure and can self-correct (e.g. adjust an invalid parameter after `params.error`) instead of hitting an opaque protocol error:

```json
{
  "isError": true,
  "content": [{ "type": "text", "text": "TokenSpot API error: params.error — Missing required parameter. Fix: check the tool's parameter list." }],
  "structuredContent": { "type": "api_error", "code": "params.error" }
}
```

Each result carries a structured `type` (`api_error`, `http_error`, `parse_error`, `auth_required`, `config_error`) and the upstream `code` when available. Retry-terminal errors include a correlation id and attempt count in the message (`[req 3_17…, 3 attempt(s)]`) for support triage. Input-validation failures stay JSON-RPC `-32602` (above); genuine internal failures remain `-32603`.

### Idempotency & Retry

- **Destructive POST requests** (`place_order` without `client_order_id`) are **never retried** to avoid duplicate orders.
- **Idempotent POST requests** (`cancel_order`, `cancel_all`, `cancel_code`) retry up to N times with exponential backoff (500ms base, 16s cap per sleep) on transient failures (connection errors, timeouts, HTTP 5xx, HTTP 429). Retry count is configurable via `EXCHANGE_MAX_RETRIES` (default 2, max 10).
- **What the LLM sees during retries (and deliberately doesn't):** retry rounds are invisible to the model — a `tools/call` is a single request-response, and mid-retry updates would require the client to opt in with a `_meta.progressToken` (`notifications/progress`), which none of the supported clients send today (declined with revival conditions — see [CONTRIBUTING.md](CONTRIBUTING.md) → Security architecture). Only the *terminal* state reaches the model: a successful call returns clean output (no "retried N times" noise — unactionable once the call succeeded), and an exhausted call returns the in-band error annotated with the correlation id and attempt count. Operators see every round in stderr (one `WARN Retrying transient error` per round + the terminal `Request failed` line, all sharing the correlation id — see [Logging](#logging)).
- **All GET requests** retry on transient failures.

## HMAC Security

API request signing enforces AppSec best practices:

- **Key entropy**: Secrets must be ≥32 bytes (256 bits). Shorter keys are rejected with a descriptive error to prevent brute-force attacks.
- **Memory safety**: Secrets are zeroized on drop via volatile writes. On Linux, `MADV_DONTDUMP` excludes heap pages from core dumps.
- **No hardcoded secrets**: Credentials are exclusively loaded from environment variables — nothing in source code or config files.

## Security Policy

Vulnerabilities are reported **privately** — Security → Advisories → Report a vulnerability — never in a public issue. Scope, response targets, and supported versions live in [SECURITY.md](SECURITY.md).

## MCP Client Configuration

Add to your MCP client config (Cursor, Windsurf, Claude Desktop, etc.):

```json
{
  "mcpServers": {
    "crypto-exchange": {
      "command": "path/to/single-tenant-crypto-exchange-mcp-server",
      "env": {
        "EXCHANGE_API_UID": "your-api-uid",
        "EXCHANGE_API_KEY_SECRET": "your-api-key-secret"
      }
    }
  }
}
```

For HTTP transport:
```json
{
  "mcpServers": {
    "crypto-exchange": {
      "url": "http://127.0.0.1:3000/mcp"
    }
  }
}
```

## Development & Architecture

Everything contributor-facing lives in **[CONTRIBUTING.md](CONTRIBUTING.md)**: build flags (including the `--all-features` requirement for the HTTP transport), the full gate set and per-suite test commands, fuzzing entry points, the architecture map, project conventions (code, protocol & dependency policy, documentation and decision records), and the commit style. Release history lives in [CHANGELOG.md](CHANGELOG.md) (Keep a Changelog) and on the [Releases](https://github.com/kyrgyzfurry/single-tenant-crypto-exchange-mcp-server/releases) page. AI coding agents start with **[AGENTS.md](AGENTS.md)** — the project-wide instruction layer that routes to the specialized `.agents/skills/` skills: the `exchange-mcp-server-*` governance set and the chain-standard `address-verification-*` family. The test-suite map — where tests live, why, and how they're categorized — is below.

Quick smoke (manual — full guide incl. the required PowerShell flag and credential cautions in [CONTRIBUTING.md](CONTRIBUTING.md) → Manual smoke):

```bash
bash scripts/mcp_inspector_test.sh    # Git Bash / WSL
# or
powershell -ExecutionPolicy Bypass -File scripts/mcp_inspector_test.ps1  # PowerShell — flag required
```

Headless prompt smoke (no Node needed; Python 3): `bash scripts/mcp_inspector_test.sh --prompt-smoke` — fetches `portfolio_review` over raw stdio JSON-RPC, verifies the embedded-resource shape (or the degradation text shape when the upstream is overridden — both pass), and prints the latency delta vs the three sequential tool calls the embed replaces.

## Test Suite

**675 tests pass + 4 ignored = 679 total** (`cargo test --all-features`; counts kept current, no dates). The 4 ignored are deliberate: one secret-zeroization test reads freed memory (UB-check-exempt — run explicitly via `-- --ignored`), two doc-tests need a runtime environment, and one is the identity-snapshot fixture generator (run explicitly via `-- --ignored` to regenerate the pinned surface). CI additionally enforces a 90% line-coverage floor (measured 93.58% Linux / 93.62% Windows — figures kept current with the gates, no dates) and a weekly fuzz smoke.

### Where tests live — and why

| Location | What | Why there |
|---|---|---|
| `tests/*.rs` (24 files) | Integration tests against the crate's public API surface | They exercise the server exactly as a consumer does; no internal access needed |
| `tests/common/` — the **mock upstream** (not a test target) | One centralized in-process TokenSpot double: a middleware-layered hyper server (recorder → scripted sequences → overrides → drift-shaped fixture router) + the single fixture table | Every tool/resource/retry test drives the real client over real HTTP against it — request shapes, hit counts, and signed headers become assertable without ever touching the exchange. A `mod.rs` in a subdirectory is not a test target, so the harness compiles into each suite without forming one itself |
| Embedded `#[cfg(test)]` modules in `src/` (274 tests) | Unit tests next to the code they verify | Adjacency keeps tests and implementation in one review unit; test-only helpers stay out of the public API via `cfg(test)` |
| `src/ws/parser_tests.rs`, `src/ws/concurrency_tests.rs` | WS parser + cache-concurrency tests | They use private `_test_*` helpers on `WsState` that are deliberately not public. **History:** separate `tests/ws_*.rs` files once existed but were never compiled by Cargo — dead code that silently verified nothing. Embedding structurally prevents that failure mode |
| Feature-gated modules (`#[cfg(all(test, feature = "transport-http"))]`) | HTTP transport tests (both JSON-RPC handshakes, connection cap) | The HTTP transport is feature-gated; its tests compile only under `--all-features`, matching how it ships |

### Categorization

| Suite | Count | Covers |
|---|---|---|
| Embedded unit | 274 | Prompt builders + prompt↔schema guard + R3 embedded-block assembler (one message per block, `[System]`/exemplar ordering), address masker (incl. env parsing, the burn-address guard, the disclosure-note helpers, and the independent `EXCHANGE_MASK_CODES` flag), PII masker (+ its note helper), WS parser/concurrency/jitter/liveness + honest unsubscribe reporting + cache drop-at-capacity/Display edges, resources + percent-decoder + the kline-template WS-interval pin, completion rate-limiting, transport (connection cap, legacy-session + 2026-07-28 stateless handshakes), logging (the transport-aware default filter incl. the `rmcp=error` stdio scope), the `create_code` funds-first gate (refusal under code masking + gate-open proof), client config (recv-window fallbacks, signing, correlation ids, the 31-byte entropy-floor boundary), the env compat reader (primary-wins-even-empty + ordered legacy aliases), `From<ClientError>` arm mapping (incl. Http via loopback-refused) + in-band tool-error categorization (parse/config/transport), address checksum verification (base58check decode, bech32/bech32m polymod with family binding, in-house keccak-256 pinned by the EIP-55 reference set), query helpers |
| `types_tests` | 128 | Type/enum deserialization round-trips, lenient id/decimal deserialization (the drift table) incl. the visitor error arms (garbage/empty/u64-overflow/float-round), the id deserializers' hex/overflow arms and u64-exact DecimalNumber, docs-fixture conformance, Display forms for every enum variant, strict-boundary rejection proofs (unknown fields outer/nested/out-of-file) |
| `private_tools_tests` | 21 | Private-read tools over the mock upstream + the signed-request contract (all four `TS-API-*` headers; the signature independently recomputed from the recorded request) + masking-disclosure note assertions |
| `destructive_tools_tests` | 15 | Request-shape proofs (exact form bodies), the duplicate-order guarantee via hit counts (no-id 500 → 1 hit; with-id → 3), cancel retries, masking outputs + disclosure notes, before-HTTP guards incl. the burn address and the `create_code` funds-first refusal (hit-count 0) |
| `public_tools_tests` | 14 | All public tools over the mock upstream: drift-shaped fixtures, id/decimal wire forms, query forwarding, in-band API errors without retry |
| `validation_tests` | 54 | Input validation: currencies, symbols, asset ids, chains, kline periods, limits, memos (incl. the 128-BYTE boundary), order ids, deposit-address ids, chain-aware withdrawal addresses incl. the sample-address guard |
| `integration_tests` | 17 | Enum serde, tool/prompt router existence, server construction, cross-server shared state, tool-description conventions + the masking-flag description tripwire |
| `inband_error_tests` | 20 | The in-band `Json::Error` arm of EVERY private tool family over the mock: `isError: true`, structured `type`/`code` surviving to the LLM, exactly one upstream hit (4xx envelopes never retry) — the first nine written longhand, the remaining eleven macro-generated (`inband_400!`: same contract, one line per family; POST families mock-only) |
| `pii_masking_tests` | 4 | `EXCHANGE_MASK_PII` default-on over the mock upstream: email/nickname (account info), key label + IP allowlist (api key info), code `client_id` (details/history/redeem/cancel) — `create_code` moved to the refusal suites (funds-first gate, 2026-10-31) |
| `server_e2e_tests` | 19 | Full-stack e2e over a duplex stdio-framing transport (spec-endorsed custom transport): handshake echo/fallback + the masking-disclosure `instructions`, capabilities == exactly {tools, resources, prompts, completions} (funds-first as a wire fact), resultType stripped for legacy peers + PRESENT via `server/discover` in BOTH lifecycles (the designed 2026-07-28 handshake, required discriminator), deterministic/stable roster, tools/call output + in-band error, resources through the real dispatcher (unknown URI → -32002, never empty contents; traversal → -32602), prompts/get wire shape (single-block messages, embedded uri/MIME/text/audience) + B4 degradation + error codes + the four text guided prompts (happy + `-32602` validation), completion contract incl. interval/currency/resource-ref arms, graceful-empty unknown args and the `-32001` rate-limit window (the suite's ONE completion-consuming test burns the process-wide 30/60s window deterministically), `-32601` unknown method |
| `ws_lifecycle_tests` | 1 | The WS run-loop over a local tokio-tungstenite server — the only executor of `run_ws_client`'s connect/message/select arms: Connected, fixture frames populate caches, server Ping answered with Pong, unsolicited Pong + Binary absorbed harmlessly (proven by a follow-up frame), clean Close → fast 200 ms reconnect, unclean drop → backoff reconnect, subscription change → re-subscribe, cancel → shutdown. Single whole-lifecycle test (the ONE env global, set pre-spawn; edition-2024 unsafe documented) |
| `process_stdio_tests` | 5 | Process wiring e2e: the real binary spawned, JSON-RPC over piped stdio (echo handshake + 40-tool roster), stdin-EOF → graceful exit-0 with timeout+kill fallback; the invalid-`RUST_LOG` leg pinning logging's fallback filter (the server still serves); the default-`RUST_LOG` leg pinning the `rmcp=error` stdio scope (a deliberate `-32602` arrives over stdout while rmcp's warn-level stderr duplicate is absent, banner still printed); and the renamed-env compatibility pair — legacy `TOKENSPOT_*` names alone still configure the server (authenticated, stderr banner-only) and the `EXCHANGE_*` primary wins when both are set; the only route into main/logging/run_stdio |
| `resources_tests` | 13 | MCP resources over the mock: the MarketsCache two-reads-one-hit proof, read paths with endpoint hit counts, and the WS-vs-HTTP resource split (trades/orderbook are cache-backed, never REST); served MIME pinned to the advertised `application/json`; fetch failures pinned to `-32603` with surviving `type`/`code` categorization through the cache boundary; `system://status` identity/auth/masking (env-pinned); ticker WS-seeded vs REST-fallback/not-found; kline seeded/miss/bad-format |
| `client_retry_tests` | 5 | Retry machinery over real HTTP: gateway-vs-envelope failure classes, synthesized 5xx/429 codes, terminal-error annotations, fresh signing on every retry attempt |
| `client_tests` | 11 | Credential validation, URL encoding, error variants |
| `hmac_tests` | 10 | HMAC-SHA256 known-answer vectors + key-entropy enforcement |
| `prompt_tests` | 9 | Prompt argument deserialization + router registration |
| `embedded_prompt_tests` | 5 | embedded prompt blocks over the mock upstream: portfolio full snapshot (5 blocks, one hit per endpoint, explicit `symbol=all`, JSON MIME + assistant audience) and balances-only honoring `include_trades=false` (zero activity hits); trading_analysis public snapshot (6 blocks, single-pair market entry, resolved period/limit forwarded, MarketsCache reuse pinned) — plus fetch-failure `Err` with structured categorization for both (the degradation trigger) |
| `identity_snapshot_tests` | 1 | The complete LLM-visible MCP surface — `serverInfo`, both `instructions` variants (authenticated/public), all 40 tools with descriptions + annotations + schemas, the 6 prompts, resources and templates — pinned to `tests/common/identity_snapshot.json`, sorted and deterministic. Release guard against accidental drift; the fixture is regenerated only through the suite's ignored generator test and hand-reviewed |
| `url_encoding_tests` | 10 | Query-encoding safety boundary |
| `api_resilience_tests` | 8 | Malformed-API-response resilience |
| `proptest_tests` | 9 | Property-based validator testing with shrinking |
| `uri_injection_tests` | 11 | Path traversal & URI injection prevention, incl. integrated percent-encoded forms (mixed-case hex, encoded NUL, benign-encoding negative control) |
| `retry_tests` | 7 | Retry classification (5xx/429/non-retryable 4xx) + ClientError Display forms |
| `secret_tests` | 5 | Zeroization, Arc-refcounting, unicode support (1 ignored — UB-exempt) |

```bash
cargo test --all-features                            # everything
cargo test --test types_tests                        # one suite
cargo test --lib                                     # embedded units only
cargo test --test proptest_tests -- --test-threads=1 # shared generators
```

Test *style* rules — naming, regression-test-per-fix, boundary testing, env-independence — live in [CONTRIBUTING.md](CONTRIBUTING.md) → Test style.

## Pre-Release Engineering History

> **History note:** the public repository is published as a fresh, squashed history — a single root commit; the pre-publication record lives only in the private history. The records below describe the engineering campaign that preceded this release; internal iterations are referred to by **date**, since no commits or tags from that period exist in the public history.

Before the public release, six internal analysis documents were fully closed by the SEP2026 remediation campaign (2026-09-09 → 2026-09-11) and **removed after their content was embedded** — every open item was either implemented, declined by documented safety decision, or deferred with an explicit trigger. The campaign ran 8 stages and closed all 44 register findings; its plan and findings register were likewise retired on 2026-09-12 after embedding (residuals embedded in [`CONTRIBUTING.md`](CONTRIBUTING.md) and `fuzz/README.md`; declined decisions → [`CONTRIBUTING.md`](CONTRIBUTING.md) → Security architecture), the audit's verified-correct conclusions are enforced by tests, and per-finding detail survives only in the internal (pre-public) history. Their unique artifacts survive in this README and `fuzz/README.md`:

- `GLM_TODO_PLAN.md` — release-polishing plan (2026-06-06); its four moved items' outcomes are recorded in the SEP2026 plan
- `DEEP_ANALYSIS_REPORT.md` — deep multi-skill analysis (2026-07-02); soundness assessments re-confirmed during the campaign (their conclusions are now test-enforced), open items indexed and resolved
- `PRE_RELEASE_AUDIT.md` — pre-release audit (2026-06-05); its unique artifact — the 27-tool live-tested list — is embedded in the verified-tools note above
- `FUZZ_ANALYSIS.md` — fuzz program record (2026-07-02→2026-09-09); its two open items live on in [`fuzz/README.md`](fuzz/README.md) → Status & Open Items
- `NICE_TO_HAVE.md` — transport/WS polish backlog (all items closed 2026-09-10/11)
- `UX_SUGGESTIONS.md` — prompt/tool UX backlog (all 9 items closed 2026-09-11)

Everything intentionally not done is recorded as a documented decision — declinations and deferred work with rationale and revival conditions live in [`CONTRIBUTING.md`](CONTRIBUTING.md) → Security architecture; open fuzz surfaces in `fuzz/README.md`.

**Security history:** RUSTSEC-2026-0185 (quinn-proto, CVSS 7.5, transitive via reqwest) — patched 2026-07-02 (quinn-proto 0.11.15). RUSTSEC-2026-0190 (anyhow unsound, deep transitive) — no local fix possible; the weekly `audit.yml` workflow surfaces the upstream bump. RUSTSEC-2026-0258 (h2 unbounded empty DATA frames, production path via hyper/reqwest) — patched 2026-09-11 (h2 0.4.19, scoped update). RUSTSEC-2026-0204 (crossbeam-epoch invalid-pointer Display, dev-only via criterion) — patched 2026-09-11 (0.9.21). RUSTSEC-2026-0285 (rustls accepting TLS 1.3 handshake messages across encryption-level boundaries, production path via reqwest/rustls-platform-verifier) — patched 2026-09-16 (rustls 0.23.45 + aws-lc-rs/aws-lc-sys/rustls-webpki patch companions, lock-only, compile-verified; a lock-only hygiene bump of libc/http-body-util rode along). Both 2026-09-11 patches were found by the first real `cargo deny` run; the 2026-09-16 patch by the embedded-resources proposal's Check 4 gate run (all four deny checks green; the seven remaining `duplicate` warnings are benign upstream major-version splits).

For the current state of the project:

- [`CONTRIBUTING.md`](CONTRIBUTING.md) — build, gates, architecture map, project conventions, commit style (contributor-facing)
- [`AGENTS.md`](AGENTS.md) — instructions for AI coding agents: the project-wide entry layer that routes to the `exchange-mcp-server-*` skills
- Live verification data stays canonical in this README: the [API Type Inconsistencies](#api-type-inconsistencies) table and the untested destructive-tools table above

## Legal Disclaimer

This MCP server is **not affiliated with, endorsed by, or sponsored by** TokenSpot Closed Joint Stock Company (Kyrgyzstan).

- **User responsibility**: By using this server, you accept all risks associated with API-based access to the TokenSpot platform, per [TokenSpot ToS §5.3](https://tokenspot.com/en/tos). You are solely responsible for all trades, withdrawals, deposits, and other actions executed through this server.
- **API key security**: Your API key and secret are loaded from environment variables. Never share them, commit them to version control, or expose them in client configuration files shared with untrusted parties.
- **Automated trading**: Automated or algorithmic trading via API may trigger account review, re-verification, or suspension under [TokenSpot ToS §12.5](https://tokenspot.com/en/tos).
- **Jurisdictional restrictions**: TokenSpot services are restricted in the EU, USA, and 40+ other jurisdictions (see [ToS §3.6-3.8](https://tokenspot.com/en/tos)). Ensure you are eligible to use the platform before deploying this server.
- **Personal use only**: TokenSpot's license ([ToS §7.1](https://tokenspot.com/en/tos)) is personal and non-commercial. Do not use this server to trade on behalf of third parties.
- **No financial advice**: This server provides no financial, investment, or trading advice. All tool outputs are raw API data.

### Prompt Security Disclosure

This server implements defense-in-depth prompt security (system prompt protection, few-shot safety exemplars, prompt injection guards, sensitive data filtering) in accordance with the [SlowMist MCP Security Checklist](https://github.com/slowmist/MCP-Security-Checklist). However:

- **The `[System]` prefix is a convention, not a guarantee**: the MCP prompts spec defines only `user` and `assistant` message roles — there is no system role in `get_prompt` results. This server therefore delivers its security rules as a User-role message prefixed `[System]`. Frontier models (Claude, GPT-4-class) generally honor the convention; others may weigh it less. The same applies to the `[Reminder]` blocks used to re-anchor safety rules *after* user input: recency helps but is not binding.
- **Prompts are advisory, not enforcement**: System messages and exemplars guide LLM behavior but do not guarantee it. An LLM may still execute destructive operations (place order, withdraw, cancel) without confirmation, especially under sophisticated prompt injection attacks.
- **No human-in-the-loop**: The server does not implement a confirmation gateway or transaction approval workflow. The LLM's decision to call a destructive tool is final.
- **LLMs are not deterministic**: The same prompt may produce different behavior across different models, MCP clients, or even repeated runs.
- **Manual verification required**: Always verify order details, withdrawal addresses, and transaction confirmations independently before relying on automated execution.
- **Embedded prompt data is a point-in-time snapshot**: `portfolio_review` inlines balances, recent trades, and open orders; `trading_analysis` inlines the pair's market entry, klines, depth, and recent public trades — all fetched at prompt-generation time, so the model may reason on stale numbers. If a fetch fails (including credential-less public mode), the prompt automatically degrades to the original tool-call instructions; it never fails outright.

By using the prompt templates, you acknowledge these limitations and accept that the server's security model provides **guidance, not guarantees**.

## License

This project is licensed under the **Apache License 2.0** — see the [`LICENSE`](LICENSE) file. Copyright © 2026 kyrgyzfurry; attribution notices live in [`NOTICE`](NOTICE).

All transitive dependencies carry permissive licenses compatible with Apache-2.0 distribution, verified via the tree-based license analysis (see the dep-bump checklist in CONTRIBUTING) — **204 crates** in the production dependency graph (dev/bench-only crates excluded; `cargo tree -e normal` basis, build-dependency edges and workspace roots excluded). Dual-license slash-forms (`MIT/Apache-2.0`) are counted with their `OR` equivalents. *(Figure moved 206 → 204: the rmcp 3.8→3.17 security update consolidated the graph — dead transitive entries pruned, jiff/jportable-atomic additions offset by lock-orphan removals.)* The full license breakdown:

| License | Crates | Examples |
|---------|--------|----------|
| Apache-2.0 OR MIT | 122 | reqwest, serde, futures, libc, tungstenite, etc. |
| MIT | 39 | tokio, hyper, schemars, rust_decimal, tracing, etc. |
| Unicode-3.0 | 18 | icu_collections, icu_normalizer, icu_properties, etc. |
| Apache-2.0 | 4 | rmcp, rmcp-macros, sync_wrapper, etc. |
| MIT OR Unlicense | 4 | memchr, cc, etc. |
| Apache-2.0 OR ISC OR MIT | 3 | rustls, hyper-rustls, rustls-pki-types |
| CDLA-Permissive-2.0 | 2 | webpki-root-certs (both versions) |
| ISC | 2 | rustls-webpki, untrusted |
| (MIT OR Apache-2.0) AND Unicode-3.0 | 2 | unicode-ident, etc. |
| Apache-2.0 OR Apache-2.0 WITH LLVM-exception OR MIT | 1 | rustix |
| Apache-2.0 OR BSL-1.0 | 1 | ryu |
| Apache-2.0 OR LGPL-2.1-or-later OR MIT | 1 | r-efi |
| (Apache-2.0 OR MIT) AND BSD-3-Clause | 1 | encoding_rs |
| ISC AND (Apache-2.0 OR ISC) | 1 | aws-lc-rs |
| ISC AND (Apache-2.0 OR ISC) AND … multi-license | 1 | aws-lc-sys |
| Apache-2.0 OR MIT OR Zlib | 1 | etc. |
| BSD-3-Clause | 1 | subtle |

No GPL, AGPL, or proprietary licenses anywhere in the dependency tree.

Beyond the shipped graph there are two more tiers, visible in **lock-scoped** listings such as plain `cargo license` (which enumerates `Cargo.lock`, not the resolved graph):

- **Dev/bench tooling — 60 crates, not shipped** (reachable only via `[dev-dependencies]`): the criterion/proptest chains, including `zerocopy` pair (Apache-2.0 OR BSD-2-Clause OR MIT), `dunce` (Apache-2.0 OR CC0-1.0 OR MIT-0), `ciborium`, `clap`, `plotters`, `rayon` — all permissive.
- **Lockfile orphans — 34 crates, in no dependency tree at all**: stale `Cargo.lock` entries from past resolutions — `quinn` family, `ring` (Apache-2.0 AND ISC), `tinyvec`/`lru-slab` (Apache-2.0 OR MIT OR Zlib), `foldhash` (Zlib), `borsh` pair, `aho-corasick`, `anyhow`, the `toml_*`/`winnow` trio, and the orphaned 0.51-era `wit-bindgen` macro internals — unreachable from this crate by any edge kind (verifiable via `cargo tree -i`; see CONTRIBUTING → license-table verification). Harmless, and pruned by the next full lock re-resolution. All permissive.

The historical "348 crates" figure recorded here earlier was such a lock-scoped run, mislabeled as production-scoped.
