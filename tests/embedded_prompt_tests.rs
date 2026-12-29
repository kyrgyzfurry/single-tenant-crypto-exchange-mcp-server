//! Embedded-resource prompt content over the mock upstream
//! (recorded test contract):
//!
//! | prompt / mode | blocks | upstream hits |
//! |------------------------|--------|----------------------------------------------------------|
//! | portfolio `None`/`true`| 5 | exactly 1 × balance_list, my_trades, order_history |
//! | portfolio `Some(false)`| 3 | 1 × balance_list, 0 × my_trades / order_history |
//! | any portfolio failure | `Err` | (the handler's degradation splice then serves the text path) |
//! | trading_analysis | 6 | 1 × markets (cache; stays 1 within TTL), kline, depth, market_trades |
//! | any trading failure | `Err` | (same degradation splice) |
//!
//! The degradation splice itself is pinned by composition: the builder-level
//! `Err` below + the text builder's own content tests + the thinness of the
//! handler's `match` (the `#[prompt]` handler needs a `RequestContext`, which
//! requires a live transport to construct).

mod common;

use common::fixtures::Blueprint;
use common::mock_upstream::MockTokenSpot;
use rmcp::model::{ContentBlock, ErrorCode, ResourceContents, Role};
use single_tenant_crypto_exchange_mcp_server::client::TokenSpotClient;
use single_tenant_crypto_exchange_mcp_server::mcp_prompts::handlers::PortfolioReviewArgs;
use single_tenant_crypto_exchange_mcp_server::mcp_tools::TokenSpotServer;

const KEY: &str = "test-key-uid";
/// ≥32 bytes so `sign()` actually executes — shorter dummies silently skip
/// the HMAC paths entirely.
const SECRET: &str = "0123456789abcdef0123456789abcdef";

async fn server_for(mock: &MockTokenSpot) -> TokenSpotServer {
    TokenSpotServer::from_client(TokenSpotClient::with_base_url(
        mock.base_url.clone(),
        KEY.to_string(),
        SECRET.to_string(),
    ))
}

/// Destructure an embedded-JSON block into `(uri, mime_type, text)`.
fn embedded(block: &ContentBlock) -> (&str, Option<&str>, &str) {
    let ContentBlock::Resource(er) = block else {
        panic!("expected an embedded resource block, got: {block:?}")
    };
    let ResourceContents::TextResourceContents {
        uri, mime_type, text, ..
    } = &er.resource
    else {
        panic!("expected text resource contents, got: {:?}", er.resource)
    };
    (uri.as_str(), mime_type.as_deref(), text.as_str())
}

/// 2026-07-28 annotations: the audience must be exactly `[assistant]`.
fn assert_assistant_only(block: &ContentBlock) {
    let ContentBlock::Resource(er) = block else {
        panic!("expected an embedded resource block, got: {block:?}")
    };
    let audience = er
        .annotations
        .as_ref()
        .and_then(|a| a.audience.as_ref())
        .map(|roles| (roles.len(), roles.iter().all(|r| matches!(r, Role::Assistant))));
    assert_eq!(
        audience,
        Some((1, true)),
        "audience must be exactly [assistant] on embedded data blocks"
    );
}

// ── Full snapshot (default include_trades) ───────────────────────────────

#[tokio::test]
async fn portfolio_review_blocks_embed_the_full_snapshot() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;

    let blocks = server
        .build_portfolio_review_blocks(&PortfolioReviewArgs { include_trades: None })
        .await
        .expect("happy path must embed");

    // Contract: intro + balances + mytrades + orders + outro = 5 blocks.
    assert_eq!(blocks.len(), 5, "got: {blocks:?}");
    assert!(
        matches!(&blocks[0], ContentBlock::Text(t) if t.text.contains("portfolio")),
        "intro text first"
    );

    let (uri, mime, text) = embedded(&blocks[1]);
    assert_eq!(uri, "tokenspot://balances/current");
    assert_eq!(mime, Some("application/json"));
    assert!(text.contains("\"currency\""), "balances JSON present: {text}");
    assert_assistant_only(&blocks[1]);

    // Distinct from the live WS trades-feed resource (`tokenspot://trades/recent`).
    let (uri, mime, _) = embedded(&blocks[2]);
    assert_eq!(uri, "tokenspot://mytrades/recent");
    assert_eq!(mime, Some("application/json"));
    assert_assistant_only(&blocks[2]);

    let (uri, mime, _) = embedded(&blocks[3]);
    assert_eq!(uri, "tokenspot://orders/open");
    assert_eq!(mime, Some("application/json"));
    assert_assistant_only(&blocks[3]);

    assert!(
        matches!(&blocks[4], ContentBlock::Text(t) if t.text.contains("optimization")),
        "outro instruction last"
    );

    // The single parallel snapshot: exactly one hit per portfolio endpoint.
    assert_eq!(mock.request_count("/asset/balance_list"), 1);
    assert_eq!(mock.request_count("/spot/my_trades"), 1);
    assert_eq!(mock.request_count("/spot/order_history"), 1);

    // order_history is queried with the explicit docs-literal params.
    let order_reqs = mock.requests_for("/spot/order_history");
    assert_eq!(order_reqs.len(), 1);
    assert!(
        order_reqs[0].query.contains("symbol=all") && order_reqs[0].query.contains("status=new"),
        "explicit symbol=all&status=new, got: {}",
        order_reqs[0].query
    );
}

// ── Balances-only (include_trades honored) ───────────────────────────

#[tokio::test]
async fn portfolio_review_blocks_honor_include_trades_false() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;

    let blocks = server
        .build_portfolio_review_blocks(&PortfolioReviewArgs {
            include_trades: Some(false),
        })
        .await
        .expect("balances-only embed must succeed");

    // Contract: intro + balances + aligned outro = 3 blocks.
    assert_eq!(blocks.len(), 3, "got: {blocks:?}");
    let (uri, mime, _) = embedded(&blocks[1]);
    assert_eq!(uri, "tokenspot://balances/current");
    assert_eq!(mime, Some("application/json"));
    assert!(
        matches!(&blocks[2], ContentBlock::Text(t) if t.text.contains("excluded")),
        "outro must be aligned to the reduced dataset"
    );

    // No trading-activity round-trips at all.
    assert_eq!(mock.request_count("/asset/balance_list"), 1);
    assert_eq!(mock.request_count("/spot/my_trades"), 0);
    assert_eq!(mock.request_count("/spot/order_history"), 0);
}

// ── Fetch failure → Err (the degradation trigger) ─────────────────────

#[tokio::test]
async fn portfolio_review_blocks_error_on_fetch_failure_for_degradation() {
    let mock = MockTokenSpot::start().await;
    // Non-retryable envelope (400 + well-formed error body): fails fast —
    // one attempt, no backoff sleeps (the same pattern as the resources'
    // structured-categorization test).
    mock.set_override("/asset/balance_list", Blueprint::status(400));
    let server = server_for(&mock).await;

    let err = server
        .build_portfolio_review_blocks(&PortfolioReviewArgs { include_trades: None })
        .await
        .expect_err("fetch failure must surface as Err — the degradation splice degrades on it");

    // Structured categorization survives (From<ClientError>): -32603
    // carrying type=api_error with the upstream code — not a flattened error.
    assert_eq!(err.code.0, ErrorCode::INTERNAL_ERROR.0);
    let data = err.data.expect("structured error data must be present");
    assert_eq!(data.get("type").and_then(|v| v.as_str()), Some("api_error"));
    assert_eq!(data.get("code").and_then(|v| v.as_str()), Some("scripted.error"));
}

// ── trading_analysis: public snapshot, MarketsCache reuse ─────────

#[tokio::test]
async fn trading_analysis_blocks_embed_the_public_snapshot() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;

    let blocks = server
        .build_trading_analysis_blocks("btcusd", 1440, 30)
        .await
        .expect("happy path must embed");

    // Contract: intro + market entry + klines + depth + trades + outro = 6.
    assert_eq!(blocks.len(), 6, "got: {blocks:?}");
    assert!(
        matches!(&blocks[0], ContentBlock::Text(t) if t.text.contains("btcusd")),
        "intro names the symbol"
    );

    // Context-economy refinement: ONLY the requested pair's entry is embedded.
    let (uri, mime, text) = embedded(&blocks[1]);
    assert_eq!(uri, "tokenspot://analysis/btcusd/market");
    assert_eq!(mime, Some("application/json"));
    assert!(
        text.contains("btcusd") && !text.contains("usdtkgs"),
        "single-entry market embed, got: {text}"
    );
    assert_assistant_only(&blocks[1]);

    for (i, suffix) in [(2, "klines"), (3, "depth"), (4, "trades")] {
        let (uri, mime, _) = embedded(&blocks[i]);
        assert_eq!(uri, format!("tokenspot://analysis/btcusd/{suffix}"));
        assert_eq!(mime, Some("application/json"));
        assert_assistant_only(&blocks[i]);
    }

    assert!(
        matches!(&blocks[5], ContentBlock::Text(t) if t.text.contains("assessment")),
        "outro instruction last"
    );

    // One parallel snapshot: exactly one hit per volatile endpoint…
    assert_eq!(mock.request_count("/spot/kline"), 1);
    assert_eq!(mock.request_count("/spot/depth"), 1);
    assert_eq!(mock.request_count("/spot/market_trades"), 1);
    // …and the kline request carries the resolved period + limit.
    let kline_reqs = mock.requests_for("/spot/kline");
    assert_eq!(kline_reqs.len(), 1);
    assert!(
        kline_reqs[0].query.contains("symbol=btcusd")
            && kline_reqs[0].query.contains("period=1440")
            && kline_reqs[0].query.contains("limit=30"),
        "resolved params forwarded, got: {}",
        kline_reqs[0].query
    );

    // MarketsCache reuse: a second embed within the TTL
    // serves the market list from the cache — still exactly ONE /markets hit,
    // while the volatile endpoints are fetched fresh per invocation.
    drop(
        server
            .build_trading_analysis_blocks("btcusd", 60, 30)
            .await
            .expect("second embed must succeed"),
    );
    assert_eq!(
        mock.request_count("/markets"),
        1,
        "market list must come from the cache"
    );
    assert_eq!(mock.request_count("/spot/kline"), 2, "klines are fetched fresh");
}

#[tokio::test]
async fn trading_analysis_blocks_error_on_fetch_failure_for_degradation() {
    let mock = MockTokenSpot::start().await;
    // Non-retryable envelope (400 + well-formed error body): fails fast —
    // one attempt, no backoff sleeps (same pattern as the portfolio test).
    mock.set_override("/spot/kline", Blueprint::status(400));
    let server = server_for(&mock).await;

    let err = server
        .build_trading_analysis_blocks("btcusd", 1440, 30)
        .await
        .expect_err("fetch failure must surface as Err — the degradation splice degrades on it");

    assert_eq!(err.code.0, ErrorCode::INTERNAL_ERROR.0);
    let data = err.data.expect("structured error data must be present");
    assert_eq!(data.get("type").and_then(|v| v.as_str()), Some("api_error"));
    assert_eq!(data.get("code").and_then(|v| v.as_str()), Some("scripted.error"));
}
