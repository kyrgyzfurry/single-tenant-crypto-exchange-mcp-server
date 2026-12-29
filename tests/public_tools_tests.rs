//! Public tools exercised end-to-end through the centralized mock upstream
//! (mock-upstream smoke + full suite). No MCP transport involved:
//! tool fns are plain `pub async fn`s on `TokenSpotServer`.

mod common;

use common::fixtures::Blueprint;
use common::mock_upstream::MockTokenSpot;
use rmcp::handler::server::wrapper::Parameters;
use single_tenant_crypto_exchange_mcp_server::client::TokenSpotClient;
use single_tenant_crypto_exchange_mcp_server::mcp_tools::TokenSpotServer;
use single_tenant_crypto_exchange_mcp_server::mcp_tools::params::{
    AssetIdParams, AssetTypeParams, KlineParams, KlinePendingParams, MarketTradesParams, PaginationParams, SymbolParams,
};
use single_tenant_crypto_exchange_mcp_server::types::AssetType;
use single_tenant_crypto_exchange_mcp_server::utils::tool_output::Json;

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

// ── smoke — proves the whole loop ─────────────────────────────────────

#[tokio::test]
async fn get_server_time_returns_mock_payload_over_http() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;

    let result = server
        .tokenspot_get_server_time()
        .await
        .expect("tool must not protocol-fail");
    let Json::Output(v) = result else {
        panic!("expected the happy path, got an in-band error")
    };
    // The live endpoint returns a bare JSON string; the tool passes it through.
    assert_eq!(v.0.server_time, "1781098253000");
    assert_eq!(mock.request_count("/system/timestamp"), 1, "exactly one upstream hit");
}

// ── public tools over the mock upstream ──────────────────────────────

#[tokio::test]
async fn get_markets_serves_fixture_markets_over_http() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;

    let Json::Output(v) = server.tokenspot_get_markets().await.expect("happy path") else {
        panic!("expected Output, got in-band error")
    };
    assert_eq!(v.0.markets.len(), 2);
    assert_eq!(v.0.markets[0].symbol, "btcusd");
    assert_eq!(mock.request_count("/markets"), 1);
}

#[tokio::test]
async fn get_market_trades_preserves_id_wire_forms() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    let params = MarketTradesParams {
        symbol: "btcusdt".to_string(),
        pagination: PaginationParams::default(),
    };

    let Json::Output(v) = server
        .tokenspot_get_market_trades(Parameters(params))
        .await
        .expect("happy path")
    else {
        panic!("expected Output")
    };
    assert_eq!(v.0.trades[0].id, "5F471E0A1B2C3D", "hex ids pass through opaque");
    assert_eq!(v.0.trades[1].id, "42", "numeric ids stringify verbatim");
    assert_eq!(mock.request_count("/spot/market_trades"), 1);
}

#[tokio::test]
async fn get_market_trades_forwards_pagination_in_query_string() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    let params = MarketTradesParams {
        symbol: "btcusdt".to_string(),
        pagination: PaginationParams {
            limit: Some(50),
            start_time: Some("2026-09-01T00:00:00Z".to_string()),
            ..PaginationParams::default()
        },
    };

    server
        .tokenspot_get_market_trades(Parameters(params))
        .await
        .expect("happy path");
    let q = mock.last_request().query;
    assert!(q.contains("symbol=btcusdt"), "query: {q}");
    assert!(q.contains("limit=50"), "query: {q}");
    // ISO timestamps are URL-encoded by the client — colons must not travel raw.
    assert!(
        q.contains("start_time=2026-09-01T00%3A00%3A00Z"),
        "ISO start_time must be percent-encoded, query: {q}"
    );
}

#[tokio::test]
async fn get_depth_parses_book_with_decimal_strings() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;

    let Json::Output(v) = server
        .tokenspot_get_depth(Parameters(SymbolParams {
            symbol: "btcusdt".to_string(),
        }))
        .await
        .expect("happy path")
    else {
        panic!("expected Output")
    };
    assert_eq!(v.0.timestamp, 1_781_098_253);
    assert_eq!(v.0.asks[0].price, "65100.00");
    assert_eq!(v.0.bids[0].volume, "0.250");
    assert_eq!(mock.request_count("/spot/depth"), 1);
}

#[tokio::test]
async fn get_kline_accepts_both_decimal_wire_forms() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    let params = KlineParams {
        symbol: "btcusdt".to_string(),
        period: Some(60),
        limit: Some(30),
        ..KlineParams::default()
    };

    let Json::Output(v) = server
        .tokenspot_get_kline(Parameters(params))
        .await
        .expect("happy path")
    else {
        panic!("expected Output")
    };
    assert_eq!(v.0.klines[0].close.to_string(), "0.1", "string decimals stay exact");
    assert_eq!(
        v.0.klines[1].close.to_string(),
        "64200.5",
        "JSON-number form normalized via shortest-repr"
    );
    assert_eq!(v.0.klines[1].time, 1_781_094_000);
}

#[tokio::test]
async fn get_kline_pending_bundles_candle_and_pending_trades() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    let params = KlinePendingParams {
        symbol: "btcusdt".to_string(),
        trade_id: 0,
        period: Some(60),
        ..KlinePendingParams::default()
    };

    let Json::Output(v) = server
        .tokenspot_get_kline_pending(Parameters(params))
        .await
        .expect("happy path")
    else {
        panic!("expected Output")
    };
    assert_eq!(v.0.k.len(), 1);
    assert_eq!(v.0.trades[0].id.as_deref(), Some("5F471E0A1B2C3D"));
}

#[tokio::test]
async fn get_assets_returns_coin_and_fiat_types() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;

    let Json::Output(v) = server
        .tokenspot_get_assets(Parameters(AssetTypeParams::default()))
        .await
        .expect("happy path")
    else {
        panic!("expected Output")
    };
    assert_eq!(v.0.assets.len(), 2);
    assert!(matches!(v.0.assets[0].asset_type, AssetType::Coin));
    assert!(matches!(v.0.assets[1].asset_type, AssetType::Fiat));
    assert_eq!(v.0.assets[0].chains[0].blockchain, "bitcoin");
}

#[tokio::test]
async fn get_assets_forwards_type_filter_in_query_string() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    let params = AssetTypeParams {
        r#type: Some(AssetType::Coin),
    };

    server
        .tokenspot_get_assets(Parameters(params))
        .await
        .expect("happy path");
    assert!(
        mock.last_request().query.contains("type=coin"),
        "query: {}",
        mock.last_request().query
    );
}

#[tokio::test]
async fn get_asset_info_absorbs_undocumented_extra_fields() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;

    let Json::Output(v) = server
        .tokenspot_get_asset_info(Parameters(AssetIdParams { id: "btc".to_string() }))
        .await
        .expect("happy path")
    else {
        panic!("expected Output")
    };
    // The fixture carries an undocumented `can_withdraw` field — live-observed
    // richer payloads must deserialize cleanly (no deny_unknown_fields).
    assert_eq!(v.0.id, "btc");
    assert!(matches!(v.0.asset_type, AssetType::Coin));
    assert_eq!(mock.request_count("/asset/info"), 1);
}

#[tokio::test]
async fn asset_info_api_error_surfaces_in_band_without_retry() {
    let mock = MockTokenSpot::start().await;
    mock.set_override("/asset/info", Blueprint::status(400));
    let server = server_for(&mock).await;

    let result = server
        .tokenspot_get_asset_info(Parameters(AssetIdParams { id: "btc".to_string() }))
        .await
        .expect("in-band result, not a protocol error");
    let Json::Error(e) = result else {
        panic!("upstream 400 must surface as an in-band error")
    };
    assert_eq!(e.is_error, Some(true), "isError must be set");
    let sc = e.structured_content.expect("structured error content");
    assert_eq!(sc["type"], "api_error", "structured type: {sc}");
    assert_eq!(sc["code"], "scripted.error", "upstream code passes through: {sc}");
    assert_eq!(mock.request_count("/asset/info"), 1, "4xx is not retried");
}

#[tokio::test]
async fn get_blockchains_lists_networks_with_confirmation_counts() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;

    let Json::Output(v) = server.tokenspot_get_blockchains().await.expect("happy path") else {
        panic!("expected Output")
    };
    assert_eq!(v.0.blockchains[0].key, "bitcoin");
    assert_eq!(v.0.blockchains[0].min_confirmations, 2);
}

#[tokio::test]
async fn get_withdraw_fees_lists_per_currency_fee_schedules() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;

    let Json::Output(v) = server.tokenspot_get_withdraw_fees().await.expect("happy path") else {
        panic!("expected Output")
    };
    assert_eq!(v.0.fees[0].currency, "btc");
    assert_eq!(v.0.fees[0].min_amount, "0.0002");
    assert_eq!(v.0.fees[0].fee[0].fee_type, "complex");
    assert_eq!(v.0.fees[0].fee[0].value, "0.00005");
}

#[tokio::test]
async fn get_client_ip_returns_mock_ip() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;

    let Json::Output(v) = server.tokenspot_get_client_ip().await.expect("happy path") else {
        panic!("expected Output")
    };
    assert_eq!(v.0.client_ip, "203.0.113.7");
    assert_eq!(mock.request_count("/system/ip"), 1);
}
