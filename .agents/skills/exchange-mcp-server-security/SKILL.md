---
name: exchange-mcp-server-security
description: "Security architecture rules for the exchange MCP server repository. Use when writing tools, masks, validators, or transport code. Keywords: security, masking, PII, burn address, destructive, HMAC, bearer, origin, DNS rebinding, path traversal, TLS, rustls, zeroization, secret, embedded prompts"
license: Apache-2.0
metadata:
  last-reviewed: 2026-12-29
---

# Exchange MCP Server — Security Architecture

Trace every security decision back to the founding principle: **client's funds first**.

## Destructive tool safety

- Run all validators (chain/currency/amount/address) **before any HTTP** — before request construction; prove it with a hit-count-0 rejection test.
- **Refuse `create_code` under CODE masking** (funds-first, 2026-10-31): the generated code would come back masked (first5+***) and irrecoverable through any API — the call would commit funds to an unusable code. Refuse BEFORE any HTTP, keyed to the independent `EXCHANGE_MASK_CODES` flag (OTC operators set it false — codes return in full, addresses stay masked). Keep reads/redeem/cancel verbatim (owners must be able to redeem).
- Reject the TRON burn sample address `T9yD14Nj9j7xAB4dbGeiX9h8unkKHxuWwb` at every entry layer (validator, tool, prompt); gate the opt-in on `EXCHANGE_ALLOW_BURN_ADDRESS=true` (exact word, any case) — keep near-misses OFF. Add sample addresses on other chains to this SAME guard under the SAME env (per-address envs are forbidden), extending the guard test in the same change.
- Require a `client_order_id` for `place_order` retries; without it, make a single attempt and never retry.
- Annotate every destructive tool with `destructive_hint = true`.

## Data masking (three independent flags)

| Flag | Covers | Default |
|---|---|---|
| `EXCHANGE_MASK_ADDRESSES` | crypto addr, fiat PAN, txids | ON |
| `EXCHANGE_MASK_CODES` | code creation gate (independent — OTC flows may disable while addresses stay masked) | ON |
| `EXCHANGE_MASK_PII` | email, nickname, key label, network_mask, client_id | ON |
| (none) | uid (signing identity, operational) | never masked |

- **Env names are `EXCHANGE_*`; every flag is also read under its legacy `TOKENSPOT_*` alias** (deprecated, removed in 2.0.0 — `env_names.rs` holds the names and their ordered alias lists). The alias applies only when the `EXCHANGE_*` name is UNSET; when both are set `EXCHANGE_*` wins; an EMPTY `EXCHANGE_*` value is honored, never treated as unset — so the fail-loud rules below keep their meaning. A legacy alias taking effect logs a transport-aware notice (warn on HTTP, debug on stdio — never on stdio stderr by default).
- Accept only the exact word `"false"` (any case) as opt-out — keep masking ON for near-misses.
- Keep masks UTF-8-boundary-safe (`floor_char_boundary`/`ceil_char_boundary`) and fuzz-tested.
- Pin mask shapes byte-exactly — extend the unit tests in `pii_masker.rs` / `address_masker.rs` when touching a mask.

## Masking disclosure (LLM-facing, 4 layers)

Remember why: a masked value an LLM can't interpret is a hallucination risk ("repair" the ellipsis) or a workflow block (can't deposit to `bc1q...mdq`). When adding a masked output, ship all four layers plus a note assertion in the mock suite:

1. State the global policy, the anti-reconstruction rule, and both env vars in the server `instructions` (initialize).
2. Name its flag in every masking tool's description (tripwire test: `masking_tools_name_their_flag_in_descriptions`).
3. Set one `masking_note` per RESPONSE (never per row) via `address_masking_note`/`pii_masking_note` (`Option<String>`, `skip_serializing_if`); word it case-specifically (deposit addresses: "cannot be used for a deposit"; withdrawal create: the SUBMITTED address was full). Give `create_code` no address note — it REFUSES under masking entirely (funds-first).
4. Put the say-so + restart hint + never-invent rule in the prompt system rules (deposit guide, withdraw); add the byte-compare limitation for withdraw.

## PII field set (fixed by 2026-10-27 docs audit)

- Mask `AccountInfo.email` → `u***@***.tld`.
- Mask `AccountInfo.nickname` / `ApiKeyInfo.name` → `F***`.
- Mask the redeemable-code `client_id` — the code response struct in `types/response_structs.rs` (`PiiMask` impl) → `63...27`.
- Mask `ApiKeyInfo.network_mask` → `***/24` (preserve prefix length, hide IPs).
- Do NOT mask `uid` — the signing identity, operationally needed.
- Never model phone/screen_name fields — none exist in the documented API, and serde drops undocumented fields (the implicit firewall). Re-audit the documented field set whenever the docs revise the account/API-key/code surfaces, and model + mask any newcomer in the same change.

## HMAC signing

- Sign with `HMAC-SHA256(TIMESTAMP + KEY_UID + RECV_WINDOW + PAYLOAD, SECRET)`.
- Enforce the ≥32-byte (256-bit) secret entropy floor; let `new_hmac` return `Err`, never panic.
- Re-sign freshly per retry attempt (test-pinned: timestamps differ).
- Share the secret as `Arc<Secret>` — non-Clone, non-Deref; treat `expose()` as the auditable access point. `Secret` zeroizes on drop (volatile writes; `MADV_DONTDUMP` on Linux only) — never hold secret material in plain types.

## HTTP transport guards

- Validate Origin (spec MUST) via `EXCHANGE_ALLOWED_ORIGINS`, defaulting to the loopback triple (`http://localhost:*`, `http://127.0.0.1:*`, `http://[::1]:*`). Treat an empty value as a startup error — **provide no disable** (the only disable scenario IS the DNS-rebinding attack).
- Validate Host with rmcp's loopback-triple default + the bind host appended.
- Guard bearer auth (spec SHOULD) with `EXCHANGE_HTTP_TOKEN` (≥32 bytes, SHA-256 digest compare): when set, require `Authorization: Bearer <token>` on every request (401 on failure); when unset, serve loopback unauthenticated but **refuse to start non-loopback**.
- Run auth OUTERMOST (tower middleware wraps rmcp's StreamableHttpService) — 401 before 403.
- Keep TLS unified on **rustls** with webpki-roots; keep `native-tls` banned in `deny.toml`.

## Path traversal

- Route all resource URIs through `reject_path_traversal` (`mcp_resources/handlers.rs`): reject `..`, `~`, `\`, NUL, and double-protocol after single-pass percent-decode; keep the decoder byte-preserving on malformed escapes.

## What NOT to do

- **Never add a `#[serde(default)] bool` for a permission field** — it silently reports "denied" for a permission the API didn't mention. Use `Option<bool>`.
- **Never hand-write a new address validator** — extend `utils/validators.rs` (single point of truth). Chain-standard formats, checksum algorithms, constants, and vectors live in the `address-verification-*` skills — implement against those, never from memory.
- **Never return `Err(McpError)` for exchange failures** — the LLM can't see protocol errors. Use `Json::Error` in-band.
- **Never log the API secret or signing headers** — no `tracing` call site may format secret material.
- **Never emit warn/error to stderr on stdio transport by default** — clients blank tool lists or display the lines in their UI (three incidents); the default filter is a crate-wide error floor (banner only). See the conventions skill's Logging & stdio section.
- **Never embed sensitive payload types in prompt content blocks** — only `Balance`/`MyTrade`/`Order`-shaped payloads may embed; `Deposit`/`Withdrawal`-shaped payloads would inline raw data past the tool-output masker (the `embed_json` policy in `mcp_prompts/handlers.rs`).

## Pairs with

- `exchange-mcp-server-conventions` — the error taxonomy (in-band `Json::Error` vs `-32602`) and the stdio/stderr class-closure rule live canonically there.
- `exchange-mcp-server-upstream-drift` — live-probe safety (read-only tools) and the drift rows behind wire-shaped fixtures.