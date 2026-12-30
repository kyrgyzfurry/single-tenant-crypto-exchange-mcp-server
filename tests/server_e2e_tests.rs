//! In-process e2e: the FULL handler stack (router,
//! ServerHandler glue, prompt/resource/tool dispatch, completions, the
//! degradation splices) over a duplex "custom transport".
//!
//! Spec endorsement: 2026-07-28 transports — custom byte-stream transports
//! SHOULD reuse stdio framing = newline-delimited JSON-RPC (verified against
//! rmcp 3.4's async_rw codec: `read_until(b'\n')` in, `push(b'\n')` out).
//! Resolves the RequestContext limitation noted in embedded_prompt_tests.
//!
//! Recorded contracts (verified against rmcp 3.4 source + the 2026-07-28
//! spec before writing): initialize echoes legacy / falls back to 2025-11-25
//! for 2026-07-28; capabilities == exactly {tools, resources, prompts,
//! completions} (funds-first as a wire fact); resultType STRIPPED for
//! legacy-negotiated peers (`strip_result_type_for_legacy_peer` — absence is
//! the correct duplex assertion; the stateless-present half is pinned in the
//! stateless HTTP transport test); unknown resource URI → -32002, never
//! empty contents; unknown prompt / missing arg / unknown completion ref →
//! -32602 (spec examples); unknown method → -32601; prompts/get wire shape:
//! single content OBJECT per message, embedded uri+mimeType+text+audience,
//! B4 degradation serves text-only; completion: values/total/hasMore, the
//! interval/currency/resource-ref arms, graceful-empty unknown args, and
//! the -32001 rate-limit MUST (this suite's ONE completion-consuming test
//! burns the process-wide window deterministically).

mod common;

use common::mock_upstream::MockTokenSpot;
use rmcp::ServiceExt;
use single_tenant_crypto_exchange_mcp_server::client::TokenSpotClient;
use single_tenant_crypto_exchange_mcp_server::mcp_tools::TokenSpotServer;
use std::time::Duration;

const KEY: &str = "test-key-uid";
/// ≥32 bytes so `sign()` actually executes — shorter dummies silently skip
/// the HMAC paths entirely.
const SECRET: &str = "0123456789abcdef0123456789abcdef";

/// One e2e session: a mock-backed server over one duplex pipe.
struct E2e {
    mock: MockTokenSpot,
    reader: tokio::io::BufReader<tokio::io::ReadHalf<tokio::io::DuplexStream>>,
    writer: tokio::io::WriteHalf<tokio::io::DuplexStream>,
    next_id: i64,
}

async fn e2e() -> E2e {
    let mock = MockTokenSpot::start().await;
    let server = TokenSpotServer::from_client(TokenSpotClient::with_base_url(
        mock.base_url.clone(),
        KEY.to_string(),
        SECRET.to_string(),
    ));
    let (client_half, server_half) = tokio::io::duplex(64 * 1024);
    // The tuple transport — the same shape rmcp's stdio() uses (verified:
    // IntoTransport for (R, W) AsyncRead/AsyncWrite halves).
    let (sr, sw) = tokio::io::split(server_half);
    let ct = tokio_util::sync::CancellationToken::new();
    tokio::spawn(async move {
        let service = server
            .serve_with_ct((sr, sw), ct)
            .await
            .expect("serve_with_ct over duplex");
        service.waiting().await.expect("service waits cleanly");
    });
    let (cr, cw) = tokio::io::split(client_half);
    E2e {
        mock,
        reader: tokio::io::BufReader::new(cr),
        writer: cw,
        next_id: 0,
    }
}

impl E2e {
    async fn send_line(&mut self, v: &serde_json::Value) {
        use tokio::io::AsyncWriteExt;
        let mut line = v.to_string();
        line.push('\n');
        self.writer.write_all(line.as_bytes()).await.expect("write to duplex");
        self.writer.flush().await.expect("flush duplex");
    }

    /// Fire a request; read NDJSON lines until the matching id answers
    /// (notifications/unrelated lines are skipped). 5 s ceiling per line so
    /// a silent server fails the test instead of hanging it.
    async fn rpc(&mut self, method: &str, params: serde_json::Value) -> serde_json::Value {
        self.next_id += 1;
        let id = self.next_id;
        self.send_line(&serde_json::json!({
            "jsonrpc": "2.0", "id": id, "method": method, "params": params
        }))
        .await;
        loop {
            let mut line = String::new();
            let n = tokio::time::timeout(Duration::from_secs(5), async {
                use tokio::io::AsyncBufReadExt;
                self.reader.read_line(&mut line).await
            })
            .await
            .expect("server must answer within 5 s")
            .expect("duplex read");
            assert!(n > 0, "server closed the pipe before answering {method}");
            let msg: serde_json::Value =
                serde_json::from_str(line.trim()).unwrap_or_else(|e| panic!("non-JSON line from server ({e}): {line}"));
            if msg.get("id").and_then(|v| v.as_i64()) == Some(id) {
                return msg;
            }
        }
    }

    async fn notify(&mut self, method: &str) {
        self.send_line(&serde_json::json!({ "jsonrpc": "2.0", "method": method }))
            .await;
    }

    /// Legacy handshake — also contract #1's permissive probe: no `_meta`
    /// anywhere, and the server serves every request regardless.
    async fn handshake(&mut self) -> serde_json::Value {
        let init = self
            .rpc(
                "initialize",
                serde_json::json!({
                    "protocolVersion": "2025-06-18",
                    "capabilities": {},
                    "clientInfo": { "name": "e2e-duplex-test", "version": "0.0.0" }
                }),
            )
            .await;
        self.notify("notifications/initialized").await;
        init
    }
}

// ── Contracts: handshake, capabilities, envelope ─────────────────────────

#[tokio::test]
async fn initialize_echoes_supported_legacy_version_and_id() {
    let mut e = e2e().await;
    let init = e.handshake().await;
    assert_eq!(init["jsonrpc"], "2.0", "envelope: {init}");
    assert_eq!(init["id"], 1, "id echo: {init}");
    assert_eq!(
        init["result"]["protocolVersion"], "2025-06-18",
        "supported legacy version echoed verbatim: {init}"
    );
    assert!(
        init.get("error").is_none(),
        "a successful initialize carries no error field: {init}"
    );
    // Global masking disclosure rides the instructions field: every client
    // sees the policy (abbreviated values are intentional; never reconstruct;
    // restart-time opt-outs) once per session, before any tool call.
    let instructions = init["result"]["instructions"].as_str().unwrap_or_default();
    assert!(
        instructions.contains("EXCHANGE_MASK_ADDRESSES=false")
            && instructions.contains("EXCHANGE_MASK_PII=false")
            && instructions.contains("EXCHANGE_MASK_CODES=false"),
        "instructions must disclose all three masking flags and their opt-outs: {instructions}"
    );
    assert!(
        instructions.contains("never guess or reconstruct"),
        "instructions must carry the anti-reconstruction rule: {instructions}"
    );
}

#[tokio::test]
async fn initialize_falls_back_to_newest_legacy_for_stateless_core_version() {
    let mut e = e2e().await;
    let init = e
        .rpc(
            "initialize",
            serde_json::json!({
                "protocolVersion": "2026-07-28",
                "capabilities": {},
                "clientInfo": { "name": "stateless-duplex-test", "version": "0.0.0" }
            }),
        )
        .await;
    assert_eq!(
        init["result"]["protocolVersion"], "2025-11-25",
        "stateless-core clients get the newest LEGACY version — the stdio twin of the HTTP test: {init}"
    );
}

#[tokio::test]
async fn handshake_advertises_exactly_the_adopted_capabilities() {
    let mut e = e2e().await;
    let init = e.handshake().await;
    let caps = &init["result"]["capabilities"];
    for adopted in ["tools", "resources", "prompts", "completions"] {
        assert!(
            caps.get(adopted).is_some(),
            "capability {adopted} must be advertised: {caps}"
        );
    }
    for declined in ["sampling", "elicitation", "roots", "logging"] {
        assert!(
            caps.get(declined).is_none(),
            "capability {declined} must NEVER be advertised (funds-first declination): {caps}"
        );
    }
    assert_eq!(
        init["result"]["serverInfo"]["name"], "TokenSpot API-compatible Crypto Exchange MCP Server",
        "our identity, not the SDK default: {}",
        init["result"]["serverInfo"]
    );
    // Pinned to the crate version rather than a literal: this assertion used to
    // carry a hand-typed copy that had to be bumped in lockstep with Cargo.toml
    // on every release — and was missed on one. The snapshot fixture is the
    // hand-reviewed literal; this is the live-wire check against the compiled value.
    assert_eq!(init["result"]["serverInfo"]["version"], env!("CARGO_PKG_VERSION"));
}

#[tokio::test]
async fn legacy_peer_results_omit_resulttype_and_serve_the_roster() {
    let mut e = e2e().await;
    e.handshake().await;
    let resp = e.rpc("tools/list", serde_json::json!({})).await;
    let result = &resp["result"];
    // SEP-2322: rmcp strips resultType for legacy-negotiated peers; the spec
    // says clients MUST treat the absent field as "complete" — absence is the
    // correct wire fact here (the stateless-present half lives in the HTTP test).
    assert!(
        result.get("resultType").is_none(),
        "legacy peer must NOT receive resultType: {resp}"
    );
    let tools = result["tools"].as_array().expect("tools array");
    assert_eq!(tools.len(), 40, "the full roster: {tools:?}");
    assert!(
        tools.iter().all(|t| t["name"].as_str().is_some()),
        "every tool carries a name"
    );
}

#[tokio::test]
async fn tools_list_is_deterministic_and_stable_across_calls_and_side_effects() {
    let mut e = e2e().await;
    e.handshake().await;
    let first = e.rpc("tools/list", serde_json::json!({})).await;
    let second = e.rpc("tools/list", serde_json::json!({})).await;
    assert_eq!(
        first["result"]["tools"], second["result"]["tools"],
        "two consecutive listings must be byte-identical (spec: deterministic order)"
    );
    // Side effects must not perturb the roster (spec: MUST NOT vary).
    let _ = e
        .rpc(
            "tools/call",
            serde_json::json!({ "name": "tokenspot_get_server_time", "arguments": {} }),
        )
        .await;
    let _ = e.rpc("resources/list", serde_json::json!({})).await;
    let third = e.rpc("tools/list", serde_json::json!({})).await;
    assert_eq!(
        first["result"]["tools"], third["result"]["tools"],
        "roster must be unchanged by tool calls and resource listings"
    );
}

// ── Drivers: tools/call over the wire ────────────────────────────────────

#[tokio::test]
async fn tools_call_returns_output_content_over_the_wire() {
    let mut e = e2e().await;
    e.handshake().await;
    let resp = e
        .rpc(
            "tools/call",
            serde_json::json!({ "name": "tokenspot_get_server_time", "arguments": {} }),
        )
        .await;
    assert!(resp.get("error").is_none(), "happy call is a result: {resp}");
    let content = resp["result"]["content"].as_array().expect("content array");
    assert!(!content.is_empty(), "content carries the payload");
    assert_eq!(e.mock.request_count("/system/timestamp"), 1, "exactly one upstream hit");
}

#[tokio::test]
async fn tools_call_in_band_error_is_a_result_not_a_protocol_error() {
    use common::fixtures::Blueprint;
    let mut e = e2e().await;
    e.mock.set_override("/asset/balance_list", Blueprint::status(400));
    e.handshake().await;
    let resp = e
        .rpc(
            "tools/call",
            serde_json::json!({ "name": "tokenspot_get_balance_list", "arguments": {} }),
        )
        .await;
    assert!(
        resp.get("error").is_none(),
        "execution failure must stay in-band (spec: not a protocol error): {resp}"
    );
    assert_eq!(resp["result"]["isError"], true, "isError surfaces on the wire");
    assert_eq!(e.mock.request_count("/asset/balance_list"), 1, "4xx fails fast");
}

// ── Contracts: resources through the real dispatcher ────────────────────

#[tokio::test]
async fn resources_read_routes_static_and_prefix_uris_through_the_dispatcher() {
    let mut e = e2e().await;
    e.handshake().await;
    let uris = [
        "system://status",
        "market://spot/list",
        "tokenspot://currencies",
        "tokenspot://blockchains",
        "tokenspot://trades/recent",
        "tokenspot://asset/btc",
    ];
    for uri in uris {
        let resp = e.rpc("resources/read", serde_json::json!({ "uri": uri })).await;
        assert!(resp.get("error").is_none(), "{uri} must serve: {resp}");
        let contents = resp["result"]["contents"]
            .as_array()
            .unwrap_or_else(|| panic!("{uri} must return contents"));
        assert!(!contents.is_empty(), "{uri}: non-empty contents");
        assert_eq!(
            contents[0]["mimeType"], "application/json",
            "{uri}: advertised MIME through the dispatcher"
        );
    }
    assert_eq!(e.mock.request_count("/markets"), 1, "market list fetched once");
    assert_eq!(e.mock.request_count("/asset/info"), 1, "asset detail fetched once");
}

#[tokio::test]
async fn resources_read_unknown_uri_is_an_error_never_empty_contents() {
    let mut e = e2e().await;
    e.handshake().await;
    let resp = e
        .rpc(
            "resources/read",
            serde_json::json!({ "uri": "tokenspot://does/not/exist" }),
        )
        .await;
    let err = resp
        .get("error")
        .unwrap_or_else(|| panic!("unknown URI must be a JSON-RPC error, got result: {resp}"));
    assert_eq!(
        err["code"], -32002,
        "our resource_not_found code (the spec's SHOULD-accept legacy form): {err}"
    );
    assert!(
        resp.get("result").is_none(),
        "spec: MUST NOT return empty contents for a nonexistent resource"
    );
    assert_eq!(err["data"]["uri"], "tokenspot://does/not/exist", "the URI is echoed");
}

#[tokio::test]
async fn resources_read_rejects_traversal_through_the_dispatcher() {
    let mut e = e2e().await;
    e.handshake().await;
    let resp = e
        .rpc("resources/read", serde_json::json!({ "uri": "../../etc/passwd" }))
        .await;
    let err = resp
        .get("error")
        .unwrap_or_else(|| panic!("traversal must be rejected: {resp}"));
    assert_eq!(err["code"], -32602, "the guard's invalid-params class: {err}");
}

// ── Contracts: prompts wire shape, degradation, errors ──────────────────

#[tokio::test]
async fn prompts_get_serves_single_block_messages_with_embedded_resources() {
    let mut e = e2e().await;
    e.handshake().await;
    let resp = e
        .rpc("prompts/get", serde_json::json!({ "name": "portfolio_review" }))
        .await;
    assert!(resp.get("error").is_none(), "happy embed: {resp}");
    let messages = resp["result"]["messages"].as_array().expect("messages array");
    // [System] + intro + 3 resources + trailing instruction = 6 messages.
    assert_eq!(messages.len(), 6, "the recorded shape: {messages:?}");
    for m in messages {
        assert!(
            m["content"].is_object(),
            "content must be a SINGLE object per message (spec), got array?: {m}"
        );
    }
    assert!(
        messages[0]["content"]["text"]
            .as_str()
            .unwrap_or("")
            .starts_with("[System]"),
        "first message carries the [System]-prefixed rules"
    );
    let resources: Vec<_> = messages.iter().filter(|m| m["content"]["type"] == "resource").collect();
    assert_eq!(resources.len(), 3, "the three embedded snapshots");
    let embedded_uris: Vec<&str> = resources
        .iter()
        .map(|r| r["content"]["resource"]["uri"].as_str().unwrap_or(""))
        .collect();
    assert_eq!(
        embedded_uris,
        vec![
            "tokenspot://balances/current",
            "tokenspot://mytrades/recent",
            "tokenspot://orders/open"
        ],
        "the recorded URI set, in order"
    );
    for r in &resources {
        let res = &r["content"]["resource"];
        assert_eq!(res["mimeType"], "application/json", "embedded MIME: {res}");
        assert!(
            res["text"].as_str().is_some_and(|t| !t.is_empty()),
            "text payload: {res}"
        );
    }
    assert_eq!(
        resources[0]["content"]["annotations"]["audience"][0], "assistant",
        "audience annotation keeps raw JSON away from human-facing rendering"
    );
    // All three upstream legs hit exactly once (the parallel snapshot).
    assert_eq!(e.mock.request_count("/asset/balance_list"), 1);
    assert_eq!(e.mock.request_count("/spot/my_trades"), 1);
    assert_eq!(e.mock.request_count("/spot/order_history"), 1);
}

#[tokio::test]
async fn prompts_get_degrades_to_text_only_when_embed_fetch_fails() {
    use common::fixtures::Blueprint;
    let mut e = e2e().await;
    e.mock.set_override("/asset/balance_list", Blueprint::status(400));
    e.handshake().await;
    let resp = e
        .rpc("prompts/get", serde_json::json!({ "name": "portfolio_review" }))
        .await;
    assert!(
        resp.get("error").is_none(),
        "B4 degradation: prompts/get never fails on data unavailability: {resp}"
    );
    let messages = resp["result"]["messages"].as_array().expect("messages");
    assert_eq!(messages.len(), 2, "text-only shape: [System] + instructions");
    assert!(
        messages.iter().all(|m| m["content"]["type"] == "text"),
        "no embedded resources on the degraded path"
    );
    let instructions = messages[1]["content"]["text"].as_str().unwrap_or_default();
    assert!(
        instructions.contains("tokenspot_get_balance_list"),
        "the degraded path serves today's tool instructions: {instructions}"
    );
    assert!(
        instructions.contains("symbol='all', status='new'"),
        "the schema-exact order-history instruction survives degradation"
    );
}

#[tokio::test]
async fn prompts_get_unknown_name_and_missing_argument_are_invalid_params() {
    let mut e = e2e().await;
    e.handshake().await;
    let resp = e
        .rpc("prompts/get", serde_json::json!({ "name": "no_such_prompt" }))
        .await;
    assert_eq!(
        resp["error"]["code"], -32602,
        "spec example: unknown prompt → invalid params: {}",
        resp["error"]
    );
    let resp = e
        .rpc("prompts/get", serde_json::json!({ "name": "trading_analysis" }))
        .await;
    assert_eq!(
        resp["error"]["code"], -32602,
        "missing required argument (symbol) → invalid params: {}",
        resp["error"]
    );
}

// ── Contracts: completion + envelope hygiene ────────────────────────────

#[tokio::test]
async fn completion_completes_prompt_arguments_with_total_and_hasmore() {
    let mut e = e2e().await;
    e.handshake().await;
    let resp = e
        .rpc(
            "completion/complete",
            serde_json::json!({
                "ref": { "type": "ref/prompt", "name": "trading_analysis" },
                "argument": { "name": "symbol", "value": "bt" }
            }),
        )
        .await;
    assert!(resp.get("error").is_none(), "completion contract: {resp}");
    let completion = &resp["result"]["completion"];
    let values = completion["values"].as_array().expect("values array");
    assert!(
        values.iter().any(|v| v == "btcusd"),
        "the fixture pair matches the 'bt' prefix: {completion}"
    );
    assert!(values.len() <= 100, "spec: at most 100 values");
    assert!(completion["total"].is_u64(), "total present: {completion}");
    assert!(completion["hasMore"].is_boolean(), "hasMore present: {completion}");

    let resp = e
        .rpc(
            "completion/complete",
            serde_json::json!({
                "ref": { "type": "ref/prompt", "name": "no_such_prompt" },
                "argument": { "name": "symbol", "value": "bt" }
            }),
        )
        .await;
    assert_eq!(
        resp["error"]["code"], -32602,
        "unknown completion ref → invalid params: {}",
        resp["error"]
    );

    // ── The remaining dispatch arms (all sequential INSIDE this test: the
    // process-wide 30/60s limiter is shared across the whole binary, so this
    // is the ONLY completion-consuming test — the rate-limit leg at the end
    // depends on that exclusivity for determinism). Budget: 7 requests
    // above + the loop burns the remainder of the 30-request window.
    let resp = e
        .rpc(
            "completion/complete",
            serde_json::json!({
                "ref": { "type": "ref/prompt", "name": "trading_analysis" },
                "argument": { "name": "interval", "value": "144" }
            }),
        )
        .await;
    let values = resp["result"]["completion"]["values"]
        .as_array()
        .unwrap_or_else(|| panic!("interval arm must answer: {resp}"));
    assert_eq!(
        values,
        &vec![serde_json::json!("1440")],
        "kline periods filtered by prefix: {resp}"
    );

    let resp = e
        .rpc(
            "completion/complete",
            serde_json::json!({
                "ref": { "type": "ref/prompt", "name": "deposit_guide" },
                "argument": { "name": "currency", "value": "b" }
            }),
        )
        .await;
    let values = resp["result"]["completion"]["values"]
        .as_array()
        .unwrap_or_else(|| panic!("currency arm must answer: {resp}"));
    assert!(
        values.iter().any(|v| v == "btc"),
        "market-derived currency matches the prefix: {resp}"
    );

    // Unknown ARGUMENT on a known prompt: graceful empty, not an error.
    let resp = e
        .rpc(
            "completion/complete",
            serde_json::json!({
                "ref": { "type": "ref/prompt", "name": "trading_analysis" },
                "argument": { "name": "no_such_argument", "value": "x" }
            }),
        )
        .await;
    assert!(
        resp.get("error").is_none(),
        "unknown argument on a known prompt is graceful-empty: {resp}"
    );
    assert_eq!(
        resp["result"]["completion"]["values"],
        serde_json::json!([]),
        "empty values by design: {resp}"
    );

    // Resource-template refs: the market symbol template completes; the
    // asset-id template is empty-by-design (no dedicated lookup API).
    let resp = e
        .rpc(
            "completion/complete",
            serde_json::json!({
                "ref": { "type": "ref/resource", "uri": "tokenspot://market/{symbol}" },
                "argument": { "name": "symbol", "value": "bt" }
            }),
        )
        .await;
    assert!(
        resp["result"]["completion"]["values"]
            .as_array()
            .is_some_and(|v| v.iter().any(|x| x == "btcusd")),
        "resource-template symbol completion routes to the same engine: {resp}"
    );
    let resp = e
        .rpc(
            "completion/complete",
            serde_json::json!({
                "ref": { "type": "ref/resource", "uri": "tokenspot://asset/{id}" },
                "argument": { "name": "id", "value": "b" }
            }),
        )
        .await;
    assert_eq!(
        resp["result"]["completion"]["values"],
        serde_json::json!([]),
        "asset ids have no lookup API — pinned empty-by-design: {resp}"
    );

    // ── The rate-limit MUST, for real: this test is the binary's only
    // completion consumer, so burning the remaining window here is
    // deterministic. The limiter runs BEFORE dispatch (spec: validate and
    // rate-limit first), so the requests above all counted against it.
    let mut limited = None;
    for _ in 0..45 {
        let resp = e
            .rpc(
                "completion/complete",
                serde_json::json!({
                    "ref": { "type": "ref/prompt", "name": "trading_analysis" },
                    "argument": { "name": "symbol", "value": "bt" }
                }),
            )
            .await;
        if resp.get("error").is_some() {
            limited = Some(resp);
            break;
        }
    }
    let limited = limited.expect("the 30/60s window must trip within 45 requests (7 spent above)");
    assert_eq!(
        limited["error"]["code"], -32001,
        "implementation-defined server-error slot, below rmcp's reserved range: {limited}"
    );
    assert_eq!(
        limited["error"]["data"]["limit"], 30,
        "the shaped error carries the limit: {limited}"
    );
    assert_eq!(
        limited["error"]["data"]["window_secs"], 60,
        "...and the window length: {limited}"
    );
}

#[tokio::test]
async fn unknown_method_is_method_not_found_with_a_shaped_error() {
    let mut e = e2e().await;
    e.handshake().await;
    let resp = e.rpc("no/such/method", serde_json::json!({})).await;
    let err = resp.get("error").unwrap_or_else(|| panic!("must error: {resp}"));
    assert_eq!(err["code"], -32601, "JSON-RPC method-not-found: {err}");
    assert!(
        err["message"].as_str().is_some_and(|m| !m.is_empty()),
        "error object carries a message: {err}"
    );
}

/// The PRESENT half of SEP-2322: the 2026-07-28 designed handshake —
/// wire method **"server/discover"** (rmcp: `const_string!(DiscoverRequestMethod
/// = "server/discover")`; the bare "discover" string answers -32601, which is
/// how this was found) — returns a DiscoverResult whose `result_type` is
/// REQUIRED (never optional). It works as an INLINE-LIFECYCLE OPENER (first
/// message, full `_meta` block) and also after a legacy initialize — see the
/// corrected sibling test below.
#[tokio::test]
async fn discover_opener_carries_resulttype_complete() {
    let mut e = e2e().await;
    // NO handshake: server/discover opens the inline (2026-07-28) lifecycle.
    let resp = e
        .rpc(
            "server/discover",
            serde_json::json!({
                "_meta": {
                    "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                    "io.modelcontextprotocol/clientInfo": {
                        "name": "e2e-duplex-test", "version": "0.0.0"
                    },
                    "io.modelcontextprotocol/clientCapabilities": {}
                }
            }),
        )
        .await;
    let result = resp
        .get("result")
        .cloned()
        .unwrap_or_else(|| panic!("discover opener must succeed (inline 2026-07-28 lifecycle): {resp}"));
    assert_eq!(
        result["resultType"], "complete",
        "DiscoverResult.result_type is REQUIRED by the 2026-07-28 schema: {result}"
    );
    let versions = result["supportedVersions"].as_array().expect("versions array");
    assert!(
        versions.iter().any(|v| v == "2025-11-25"),
        "our newest supported legacy version is listed: {result}"
    );
    assert!(
        result["capabilities"].is_object(),
        "discovery carries the capability set: {result}"
    );
}

/// Corrected pin (the third gate iteration): `server/discover` serves BOTH
/// lifecycles — as an inline opener AND after a legacy initialize. The two
/// earlier -32601 observations were ALWAYS the bare-"discover" method name
/// failing deserialization, not a legacy-session gate (rmcp's dispatch has
/// none for discover). This test pins that corrected understanding.
#[tokio::test]
async fn discover_also_serves_after_legacy_handshake() {
    let mut e = e2e().await;
    e.handshake().await;
    let resp = e
        .rpc(
            "server/discover",
            serde_json::json!({
                "_meta": {
                    "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                    "io.modelcontextprotocol/clientInfo": {
                        "name": "e2e-duplex-test", "version": "0.0.0"
                    },
                    "io.modelcontextprotocol/clientCapabilities": {}
                }
            }),
        )
        .await;
    let result = resp
        .get("result")
        .cloned()
        .unwrap_or_else(|| panic!("server/discover serves legacy sessions too — no lifecycle gate: {resp}"));
    assert_eq!(
        result["resultType"], "complete",
        "the REQUIRED discriminator is served in both lifecycles: {result}"
    );
}

// ── Coverage close-out: the four text-path guided prompts ──────────────

/// The four text-only guided prompts over the wire (the embedded pair is
/// covered above): each builds purely — no upstream round-trip — with the
/// `[System]`-prefixed rules message first and tool-referencing instructions.
/// A table-loop, not four near-duplicate tests (the L1 lesson).
#[tokio::test]
async fn prompts_get_serves_the_four_text_guided_prompts() {
    let mut e = e2e().await;
    e.handshake().await;
    let cases: &[(&str, serde_json::Value, &str, &str)] = &[
        (
            "deposit_guide",
            serde_json::json!({ "currency": "btc" }),
            "tokenspot_get_deposit_addresses",
            "deposit addresses",
        ),
        (
            "place_order_guided",
            // NOTE the JSON field name: order_type carries #[serde(rename = "type")].
            serde_json::json!({ "symbol": "btcusd", "side": "buy", "volume": "1", "type": "market" }),
            "tokenspot_place_order",
            "place the order",
        ),
        (
            "withdraw_guided",
            serde_json::json!({
                "currency": "btc", "amount": "0.1",
                "address": "bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq"
            }),
            "tokenspot_create_withdrawal",
            "withdrawal",
        ),
        (
            "cancel_order_guided",
            serde_json::json!({ "order_id": "42", "symbol": "btcusd" }),
            "tokenspot_cancel_order",
            "cancel",
        ),
    ];
    for (name, arguments, tool_ref, topic) in cases {
        let resp = e
            .rpc(
                "prompts/get",
                serde_json::json!({ "name": name, "arguments": arguments }),
            )
            .await;
        assert!(resp.get("error").is_none(), "{name} must build: {resp}");
        let messages = resp["result"]["messages"]
            .as_array()
            .unwrap_or_else(|| panic!("{name} serves messages: {resp}"));
        assert!(!messages.is_empty(), "{name} messages non-empty");
        let first = messages[0]["content"]["text"]
            .as_str()
            .unwrap_or_else(|| panic!("{name} first message is text content: {resp}"));
        assert!(
            first.starts_with("[System]\n"),
            "{name} keeps the [System] prefix: {first}"
        );
        let joined = messages
            .iter()
            .filter_map(|m| m["content"]["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(joined.contains(tool_ref), "{name} references {tool_ref}: {joined}");
        assert!(
            joined.to_lowercase().contains(topic),
            "{name} stays on its {topic} topic: {joined}"
        );
    }
}

/// Each guided prompt's argument validation is a -32602 protocol error over
/// the wire (uppercase currency, bad side, negative amount, uppercase symbol)
/// — the same builders the unit tests exercise, proven through the handler.
#[tokio::test]
async fn prompts_get_rejects_invalid_guided_prompt_arguments() {
    let mut e = e2e().await;
    e.handshake().await;
    let cases: &[(&str, serde_json::Value)] = &[
        ("deposit_guide", serde_json::json!({ "currency": "BTC" })),
        (
            "place_order_guided",
            serde_json::json!({ "symbol": "btcusd", "side": "up", "volume": "1", "type": "market" }),
        ),
        (
            "withdraw_guided",
            serde_json::json!({
                "currency": "btc", "amount": "-1",
                "address": "bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq"
            }),
        ),
        ("cancel_order_guided", serde_json::json!({ "symbol": "BTCUSD" })),
    ];
    for (name, arguments) in cases {
        let resp = e
            .rpc(
                "prompts/get",
                serde_json::json!({ "name": name, "arguments": arguments }),
            )
            .await;
        assert_eq!(
            resp["error"]["code"], -32602,
            "{name} rejects invalid args as invalid params: {resp}"
        );
    }
}
