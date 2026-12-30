# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the versions follow
[Semantic Versioning](https://semver.org/). Every user-visible change lands
under *Unreleased* in the same commit as the change; a release turns that
section into its own heading and ships it as the GitHub Release body.

## [Unreleased]

_Nothing yet._

## [1.1.0] - 2026-12-30

The only wire-visible change is the `tokenspot_get_deposit_address` input schema (`id`: integer → string), which is the fix below.

### Fixed

- `tokenspot_get_deposit_address` now accepts the hex-string identifiers the API issues and forwards them verbatim. Its `id` parameter was typed as an integer, so clients could not pass a real id, and the handler base-converted any hex value to decimal before the lookup — the tool could not fetch any real address. Live-verified on both chains.
- The `pii_masking` fuzz target is declared to cargo-fuzz; the weekly fuzz smoke asked for it by name and the build failed.

### Added

- Community and release hygiene: `SECURITY.md` (private vulnerability reporting, funds-first scope, response targets), the Contributor Covenant 3.0, issue forms that forbid secrets in pasted output, a pull request template encoding the house gates, this changelog as the release record, and an accessibility statement.
- The README documents the prebuilt release binaries (download, checksum verification, `cargo install --git`) and carries CI, release, MSRV, and license badges.

### Changed

- `package.homepage` is dropped from `Cargo.toml` (redundant with `repository`; cargo's `redundant_homepage` lint).
- The README's API type table records a *Server type* column, rows for the drift the code already absorbed, and the live-confirmed per-endpoint behaviour of `DepositAddress.currency` (`/info` returns none); its verified-tools note states that `tokenspot_get_deposit_address` is verified only since the fix.

## [1.0.0] - 2026-12-29

First public release. A Rust MCP server built on the TokenSpot exchange API —
fully compatible with it — and designed to become exchange-agnostic: every
dialect-specific constant is isolated in `src/exchange/` behind the reserved
`EXCHANGE` selector. The TokenSpot dialect is the only one today; the
transformation is tracked in [#1](https://github.com/kyrgyzfurry/single-tenant-crypto-exchange-mcp-server/issues/1).

### Added

- 40 tools across public market data, account, spot trading, deposits,
  withdrawals, TokenSpot codes, and WebSocket stream management; 6 guided
  prompts, two of them embedding live data as resources with a text-only
  fallback; MCP resources and templates; argument completions (symbol, kline
  period, currency) with input validation and rate limiting.
- Transports: stdio (default) and Streamable HTTP (feature `transport-http`),
  the latter with a bearer-token guard, Origin and Host allowlists, and a
  connection cap.
- A background WebSocket market-data cache with auto-reconnect, pong-verified
  liveness, and in-band status reporting.
- Data masking, on by default under three independent flags —
  `EXCHANGE_MASK_ADDRESSES`, `EXCHANGE_MASK_CODES`, `EXCHANGE_MASK_PII` — with
  a `masking_note` disclosure on every affected response and the policy stated
  in the server instructions.
- Prebuilt release binaries for Linux x86_64 and Windows x86_64, published with
  `SHA256SUMS` by a tag-triggered workflow that smokes each binary before
  packaging it.
- Environment variables under the `EXCHANGE_*` prefix, the credential variables
  named after the exchange UI (`EXCHANGE_API_UID`, `EXCHANGE_API_KEY_SECRET`);
  every variable also accepts its legacy `TOKENSPOT_*` name — deprecated,
  removed in 2.0.0, with the primary name winning whenever both are set.
- Community health files: a security policy (`SECURITY.md`, private vulnerability
  reporting), the Contributor Covenant 3.0, issue forms, a pull request
  template, this changelog, and an accessibility statement.

### Security

- Client's funds first: destructive tools validate before any HTTP request;
  `create_code` refuses while code masking is on (a masked code would be
  irrecoverable); the canonical burn addresses are rejected unless the operator
  opts in with `EXCHANGE_ALLOW_BURN_ADDRESS=true`; destructive POSTs retry only
  with a `client_order_id`.
- HMAC-SHA256 request signing with a ≥32-byte secret floor and zeroization on
  drop; exchange failures surface in-band for the model to read, while input
  validation stays a protocol error.

### Known limitations

- Only the TokenSpot dialect is available.
- `create_code`, `deposit_code`, and `cancel_code` have not been exercised
  against the live API; the other 37 tools have (see the README's
  destructive-tools table).
- Release binaries are unsigned; verify them against `SHA256SUMS`.

[Unreleased]: https://github.com/kyrgyzfurry/single-tenant-crypto-exchange-mcp-server/compare/v1.1.0...HEAD
[1.1.0]: https://github.com/kyrgyzfurry/single-tenant-crypto-exchange-mcp-server/releases/tag/v1.1.0
[1.0.0]: https://github.com/kyrgyzfurry/single-tenant-crypto-exchange-mcp-server/releases/tag/v1.0.0
