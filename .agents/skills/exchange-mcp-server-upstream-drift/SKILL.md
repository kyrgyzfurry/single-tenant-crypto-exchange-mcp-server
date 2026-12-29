---
name: exchange-mcp-server-upstream-drift
description: "Upstream API drift discipline for the exchange MCP server repository. Use when changing fixtures, investigating live-vs-docs differences, extending lenient deserializers, or running live probes. Keywords: drift, fixtures, live probe, lenient serde, wire, upstream, exchange API, toosmall, 451, docs audit, live verification, degradation window"
license: Apache-2.0
metadata:
  last-reviewed: 2026-12-29
---

# Exchange MCP Server — Upstream Drift Discipline

Assume the exchange API is documented-but-imperfect; practice engineered tolerance plus recorded truth. Canonical records: README → API drift register; CONTRIBUTING → Upstream drift protocol.

## The arbitration rule

- **Arbitrate by the wire, not the docs.** When adapting code to a live-observed form, land a **drift-table row + a fixture shaped by it in the same PR** — fixtures and the drift table are co-maintained or the mock drifts into fiction.
- Never "fix" a fixture to match the docs when live showed otherwise — treat the fixture AS the recorded observation.

## Defensive wire patterns (deliberate tolerance)

- Keep response structs **lenient** (no `deny_unknown_fields`): drop undocumented extras — the implicit firewall (undocumented fields never reach output).
- Absorb documented-but-odd forms with the tolerant visitors: `IdVisitor` (numeric/hex/wide-u64 ids), `count_visitor` (int / decimal-string / rounded-float counts), `DecimalNumber` (number-or-padded-string decimals).
- Tighten a visitor ONLY with a drift row proving the form is gone from the live wire.
- Keep param structs strict (`deny_unknown_fields`) — the client speaks there; the exchange speaks in responses.

## Live-probe safety (funds first)

- Probe live with **read-only tools only**: every `get_*` tool plus `ws_status` is safe.
- **Never call live:** `place_order`, `cancel_order`, `cancel_all`, `create_withdrawal`, `create_code`, `cancel_code`, `deposit_code`, `create_deposit_address` — keep them mock-proven only, no exceptions.
- Use the not-found triple as the canonical regression probe — `order_info id=1`, `withdrawal_info id=1`, `code_details id=999` (in-band error path + stdio stderr hygiene in one shot).
- Record every session observation as a drift row — an observation without a row is lost knowledge.
- Treat degradation windows as free validation drills: in a timeout window, expect in-band `http_error` with the retry-ladder annotation (`N attempt(s)`); in a 4xx window, expect in-band `api_error` with a single attempt. Treat a drill producing a protocol error or a hang as a finding.

## Standing precedents (the pattern library)

- `"toosmall"` deposit status: live-observed, absent from the docs' filter enum — resolve with the pattern: lenient enum parse + drift row (open until the row lands).
- HTTP 451 upstream: client-conditional (direct fetch refused, proxied served) — characterize it, don't call it a shutdown (recorded in the README drift register).
- `Market.price_precision`/`volume_precision`: present on the live wire, undocumented → stay dropped by the lenient struct; model only when a consumer needs them.
- `ext_markets` trades feed: rare-event stream, silent in normal conditions — keep the parser for the documented shape; point common needs at REST `get_market_trades`.

## Watch protocol

- Re-verify enums/fields against the live wire whenever the docs revise an endpoint; on new drift, land row + fixture (+ a note assertion when a masked output is involved).
- On upstream health oddities, re-verify `/system/timestamp` + `/markets`; on sustained outage, add a README operator note.

## What NOT to do

- **Never assert on live API responses in tests** — land observations as fixtures; pin fixtures.
- **Never probe a destructive tool live** — no exception, no "just once".
- **Never extend a visitor for a form only the docs claim** — tolerate what the wire sends, not what the docs wish.

## Pairs with

- `exchange-mcp-server-testing` — the fixture/drift-row co-maintenance rule above is the same-PR rule the testing skill's fixture bullet names; this skill owns the canonical wording.
- `exchange-mcp-server-conventions` — the strict-params/lenient-responses serde boundary lives canonically there.