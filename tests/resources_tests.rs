//! MCP resources over the mock upstream, including the MarketsCache proof:
//! the second `market://spot/list` read is served from cache (exactly ONE upstream
//! hit). Drives the per-resource handler functions directly — the same surface the
//! embedded tests exercise via `super::*`.

mod common;
use common::fixtures::Blueprint;
use common::mock_upstream::MockTokenSpot;
use rmcp::model::{ErrorCode, ResourceContents};
use single_tenant_crypto_exchange_mcp_server::client::TokenSpotClient;
use single_tenant_crypto_exchange_mcp_server::mcp_resources::handlers::{
    read_asset_detail, read_blockchains, read_currencies, read_kline, read_market_list, read_market_ticker,
    read_orderbook, read_recent_trades, read_system_status,
};
use single_tenant_crypto_exchange_mcp_server::mcp_tools::TokenSpotServer;
use single_tenant_crypto_exchange_mcp_server::utils::address_masker::masking_enabled;
use single_tenant_crypto_exchange_mcp_server::utils::pii_masker::pii_masking_enabled;
use single_tenant_crypto_exchange_mcp_server::ws::client::parse_and_update;

const KEY: &str = "test-key-uid";
const SECRET: &str = "0123456789abcdef0123456789abcdef";

async fn server_for(mock: &MockTokenSpot) -> TokenSpotServer {
    TokenSpotServer::from_client(TokenSpotClient::with_base_url(
        mock.base_url.clone(),
        KEY.into(),
        SECRET.into(),
    ))
}

/// Extract the text payload of the (single) resource content.
/// (`TextResourceContents` — the variant name in rmcp 3.x; the enum is
/// `#[non_exhaustive]`, which the let-else fallback arm satisfies.)
fn text_of(result: &rmcp::model::ReadResourceResult) -> String {
    let ResourceContents::TextResourceContents { text, .. } = &result.contents[0] else {
        panic!("expected a text resource content");
    };
    text.clone()
}

#[tokio::test]
async fn market_list_resource_serves_second_read_from_cache() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    let first = read_market_list(&server, "market://spot/list".into())
        .await
        .expect("first read");
    let second = read_market_list(&server, "market://spot/list".into())
        .await
        .expect("second read");
    assert_eq!(text_of(&first), text_of(&second), "identical payload");
    assert!(!text_of(&first).is_empty(), "the markets payload is rendered");
    assert_eq!(
        mock.request_count("/markets"),
        1,
        "MarketsCache (60 s TTL) serves the second read — one upstream hit total"
    );
}

#[tokio::test]
async fn currencies_resource_lists_from_asset_endpoint() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    let result = read_currencies(&server, "tokenspot://currencies".into())
        .await
        .expect("read");
    assert!(text_of(&result).contains("btc"), "currency list rendered");
    assert_eq!(mock.request_count("/asset/list"), 1);
}

#[tokio::test]
async fn blockchains_resource_lists_supported_networks() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    let result = read_blockchains(&server, "tokenspot://blockchains".into())
        .await
        .expect("read");
    assert!(text_of(&result).contains("bitcoin"), "blockchain list rendered");
    assert_eq!(mock.request_count("/asset/blockchains"), 1);
}

/// The trades feed resource is WS-cache-backed (the `ext_markets` stream), never a
/// REST call — pinned here so nobody "fixes" it into an HTTP fetch by mistake.
#[tokio::test]
async fn recent_trades_resource_reads_ws_cache_without_http() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    read_recent_trades(&server, "tokenspot://trades/recent".into())
        .await
        .expect("empty WS cache still serves the resource (empty feed)");
    assert_eq!(
        mock.request_count("/spot/market_trades"),
        0,
        "the trades resource reads the WS cache — zero REST hits"
    );
}

/// Cache-miss contract: the orderbook resource demands a WS subscription and says so
/// with a structured, actionable error (hint names ws_subscribe and the symbol) —
/// and never silently falls back to a REST depth call.
#[tokio::test]
async fn orderbook_resource_requires_ws_subscription_with_structured_hint() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    let err = read_orderbook(&server, "tokenspot://orderbook/btcusdt".into(), "btcusdt")
        .await
        .expect_err("cache miss without a subscription is an error");
    let msg = err.to_string();
    assert!(msg.contains("not in cache"), "names the miss: {msg}");
    assert!(msg.contains("btcusdt"), "names the symbol: {msg}");
    assert!(
        msg.contains("ws_subscribe") || msg.contains("stream"),
        "carries the actionable hint: {msg}"
    );
    assert_eq!(
        mock.request_count("/spot/depth"),
        0,
        "WS-cache-backed by design — no REST fallback"
    );
}

#[tokio::test]
async fn asset_detail_resource_forwards_id_in_query() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    let result = read_asset_detail(&server, "tokenspot://asset/btc".into(), "btc")
        .await
        .expect("read");
    assert!(text_of(&result).contains("btc"), "asset detail rendered");
    let requests = mock.requests_for("/asset/info");
    assert_eq!(requests.len(), 1);
    assert!(
        requests[0].query.contains("id=btc"),
        "path-decoded id forwarded: {}",
        requests[0].query
    );
}

/// Served contents must carry the MIME type the list descriptors advertise —
/// `application/json`, not the `text()` helper's `text/plain` default.
#[tokio::test]
async fn resource_contents_carry_advertised_json_mime() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    let result = read_market_list(&server, "market://spot/list".into())
        .await
        .expect("read");
    let ResourceContents::TextResourceContents { mime_type, .. } = &result.contents[0] else {
        panic!("expected a text resource content");
    };
    assert_eq!(
        mime_type.as_deref(),
        Some("application/json"),
        "served MIME must match the advertised application/json"
    );
}

/// Resource fetch failures must surface the structured categorization from
/// `From<ClientError>` — JSON-RPC `-32603` per the MCP spec's internal-error
/// guidance, with the `type`/`code` fields intact — never a flattened,
/// context-free error. The mock scripts a non-retryable application-level
/// 400 envelope, so the read fails fast in exactly one attempt.
#[tokio::test]
async fn resource_fetch_failure_surfaces_structured_categorization() {
    let mock = MockTokenSpot::start().await;
    mock.push_sequence("/markets", vec![Blueprint::status(400)]);
    let server = server_for(&mock).await;
    let err = read_market_list(&server, "market://spot/list".into())
        .await
        .expect_err("upstream failure must fail the read");
    assert_eq!(
        err.code.0,
        ErrorCode::INTERNAL_ERROR.0,
        "fetch failures are internal errors — spec: servers SHOULD return -32603"
    );
    let data = err.data.expect("structured error data must be present");
    assert_eq!(
        data.get("type").and_then(|v| v.as_str()),
        Some("api_error"),
        "categorization must survive the resource boundary: {data}"
    );
    assert_eq!(
        data.get("code").and_then(|v| v.as_str()),
        Some("scripted.error"),
        "upstream code must survive the resource boundary: {data}"
    );
}

// ── system_status + the WS-seeded arms ───────────────────────────────

/// `system://status` is fully server-local: identity, auth state, masking —
/// zero upstream calls. `address_masking` is asserted against a same-test
/// `masking_enabled()` call (env-independent by construction), never a
/// hardcoded bool.
#[tokio::test]
async fn system_status_resource_reports_identity_auth_and_masking() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    let result = read_system_status(&server, "system://status".into())
        .await
        .expect("status read");
    let v: serde_json::Value = serde_json::from_str(&text_of(&result)).expect("status payload is JSON");
    assert_eq!(
        v["server"], "TokenSpot API-compatible Crypto Exchange MCP Server",
        "identity: {v}"
    );
    assert_eq!(
        v["version"],
        env!("CARGO_PKG_VERSION"),
        "version tracks the package manifest (same package in integration tests): {v}"
    );
    assert_eq!(v["authenticated"], true, "server_for carries credentials: {v}");
    assert_eq!(
        v["address_masking"],
        serde_json::Value::Bool(masking_enabled()),
        "masking flag equals a same-test read of the same env: {v}"
    );
    assert_eq!(
        v["pii_masking"],
        serde_json::Value::Bool(pii_masking_enabled()),
        "PII flag equals a same-test read of the same env: {v}"
    );
    assert_eq!(
        v["code_masking"],
        serde_json::Value::Bool(
            single_tenant_crypto_exchange_mcp_server::utils::address_masker::codes_masking_enabled()
        ),
        "code flag equals a same-test read of the same env: {v}"
    );
}

/// Seeds the WS cache through the PUBLIC parse path (`parse_and_update` — the
/// same routing the live loop uses), then proves the ticker resource prefers
/// the cache: the seeded `last` price is served and /markets is never hit.
#[tokio::test]
async fn market_ticker_serves_seeded_ws_cache_without_rest() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    parse_and_update(
        r#"{"btcusdt.ticker":{"low":"63000","high":"65000","last":"64250.5","rlast":"64250.5","at":1781000000,"open":"64000","base_volume":"123.45","quote_volume":"7938000.0","sell":"64251","buy":"64250","price_change_percent":"0.39","market_cap":"5337.65"}}"#,
        server.ws_state(),
    )
    .await;
    let result = read_market_ticker(&server, "tokenspot://market/btcusdt".into(), "btcusdt")
        .await
        .expect("seeded ticker must serve");
    assert!(
        text_of(&result).contains("64250.5"),
        "the seeded WS last-price is served: {}",
        text_of(&result)
    );
    assert_eq!(
        mock.request_count("/markets"),
        0,
        "WS-cache hit — pinned so nobody fixes it into an eager REST fetch"
    );
}

/// Without a seeded cache entry the ticker falls back to REST and filters the
/// requested symbol client-side (GET /markets has no query params — the docs
/// note ?symbol= is silently ignored); an absent symbol is a resource 404.
#[tokio::test]
async fn market_ticker_rest_fallback_filters_and_not_found_errors() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    let hit = read_market_ticker(&server, "tokenspot://market/btcusd".into(), "btcusd")
        .await
        .expect("fixture pair must resolve via REST fallback");
    assert!(text_of(&hit).contains("btcusd"), "filtered entry: {}", text_of(&hit));
    let err = read_market_ticker(&server, "tokenspot://market/dogeusd".into(), "dogeusd")
        .await
        .expect_err("a symbol absent from the market list is an error");
    assert!(err.to_string().contains("Market not found"), "names the miss: {err}");
    assert_eq!(
        mock.request_count("/markets"),
        1,
        "the fallback fetched once — the second lookup reuses the MarketsCache"
    );
}

/// Kline resource happy path: a seeded `{pair}-kline-1m` cache entry serves
/// the exact candle payload.
#[tokio::test]
async fn kline_resource_serves_seeded_ws_cache() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    parse_and_update(
        r#"{"btcusdt-kline-1m":{"close":"64250.5","high":"64300","low":"64100","open":"64200","time":1781000000,"volume":"12.5"}}"#,
        server.ws_state(),
    )
    .await;
    let result = read_kline(&server, "tokenspot://kline/btcusdt/1m".into(), "btcusdt/1m")
        .await
        .expect("seeded kline must serve");
    assert!(
        text_of(&result).contains("64250.5"),
        "the seeded close is served: {}",
        text_of(&result)
    );
}

/// Both kline failure modes: a malformed path (no interval) is `-32602` with
/// the format spelled out; a well-formed but unseeded pair is a resource 404
/// carrying the subscribe hint.
#[tokio::test]
async fn kline_resource_rejects_bad_format_and_reports_misses() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    let err = read_kline(&server, "tokenspot://kline/btcusdt".into(), "btcusdt")
        .await
        .expect_err("a path without an interval must fail");
    assert!(
        err.to_string().contains("Invalid kline URI format"),
        "the error spells out the expected format: {err}"
    );
    let err = read_kline(&server, "tokenspot://kline/ethusdt/1m".into(), "ethusdt/1m")
        .await
        .expect_err("an unseeded pair is a cache miss, not an empty serve");
    assert!(err.to_string().contains("Kline not in cache"), "names the miss: {err}");
    // The subscribe hint lives in the structured data, not the Display text —
    // same split as the orderbook miss (whose message says "stream").
    let data = err.data.expect("the miss carries a structured hint");
    let hint = data.get("hint").and_then(|v| v.as_str()).expect("hint field");
    assert!(
        hint.contains("ws_subscribe"),
        "carries the actionable subscribe hint: {data}"
    );
}
