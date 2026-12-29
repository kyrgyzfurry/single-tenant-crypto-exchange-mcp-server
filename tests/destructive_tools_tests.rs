//! Destructive tools over the mock upstream: exact request shapes (form bodies),
//! retry-idempotency proofs (hit counts), and masking of sensitive outputs. Every
//! assertion runs against `tests/common/fixtures.rs` — never the live exchange.

mod common;
use common::fixtures::Blueprint;
use common::mock_upstream::MockTokenSpot;
use rmcp::handler::server::wrapper::Parameters;
use single_tenant_crypto_exchange_mcp_server::client::TokenSpotClient;
use single_tenant_crypto_exchange_mcp_server::mcp_tools::TokenSpotServer;
use single_tenant_crypto_exchange_mcp_server::mcp_tools::params::{
    CancelAllParams, CodeIdParams, CodeStringParams, CreateCodeParams, CreateDepositAddressParams,
    CreateWithdrawalParams, OrderIdParams, PlaceOrderParams,
};
use single_tenant_crypto_exchange_mcp_server::types::{OrderSide, OrderType, VolumeUnit};
use single_tenant_crypto_exchange_mcp_server::utils::tool_output::Json;
use single_tenant_crypto_exchange_mcp_server::utils::validators::TRON_BURN_SAMPLE_ADDRESS;

const KEY: &str = "test-key-uid";
/// >=32 bytes so `sign()` actually executes — shorter dummies silently skip HMAC paths.
const SECRET: &str = "0123456789abcdef0123456789abcdef";

async fn server_for(mock: &MockTokenSpot) -> TokenSpotServer {
    TokenSpotServer::from_client(TokenSpotClient::with_base_url(
        mock.base_url.clone(),
        KEY.into(),
        SECRET.into(),
    ))
}

fn limit_buy(client_order_id: Option<&str>) -> PlaceOrderParams {
    PlaceOrderParams {
        symbol: "btcusdt".into(),
        side: OrderSide::Buy,
        volume: "0.001".into(),
        r#type: OrderType::Limit,
        volume_unit: VolumeUnit::Quote,
        price: Some("65000".into()),
        client_order_id: client_order_id.map(Into::into),
    }
}

fn market_buy() -> PlaceOrderParams {
    PlaceOrderParams {
        symbol: "btcusdt".into(),
        side: OrderSide::Buy,
        volume: "25".into(),
        r#type: OrderType::Market,
        volume_unit: VolumeUnit::Quote,
        price: None,
        client_order_id: None,
    }
}

/// Form bodies are order-insensitive at the HTTP layer — compare as sorted pairs.
fn form_pairs(body: &str) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = serde_urlencoded::from_str(body).expect("form body");
    pairs.sort();
    pairs
}

// ===== place_order: exact request shape =====

#[tokio::test]
async fn place_order_limit_posts_exact_form_body() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    server
        .tokenspot_place_order(Parameters(limit_buy(Some("7055855"))))
        .await
        .expect("ok");
    let req = mock.last_request();
    assert_eq!(req.method, "POST");
    assert_eq!(req.path, "/spot/order");
    assert_eq!(
        form_pairs(&req.body),
        vec![
            ("client_order_id".into(), "7055855".into()),
            ("price".into(), "65000".into()),
            ("side".into(), "buy".into()),
            ("symbol".into(), "btcusdt".into()),
            ("type".into(), "limit".into()),
            ("volume".into(), "0.001".into()),
            ("volume_unit".into(), "quote".into()),
        ]
    );
}

#[tokio::test]
async fn place_order_market_posts_minimal_body() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    server
        .tokenspot_place_order(Parameters(market_buy()))
        .await
        .expect("ok");
    // Market order: exactly the 5 mandatory fields — no price, no client_order_id.
    assert_eq!(
        form_pairs(&mock.last_request().body),
        vec![
            ("side".into(), "buy".into()),
            ("symbol".into(), "btcusdt".into()),
            ("type".into(), "market".into()),
            ("volume".into(), "25".into()),
            ("volume_unit".into(), "quote".into()),
        ]
    );
}

// ===== place_order: the duplicate-order guarantee =====

#[tokio::test]
async fn place_order_without_client_order_id_never_retries_on_500() {
    let mock = MockTokenSpot::start().await;
    mock.push_sequence("/spot/order", vec![Blueprint::gateway(500); 3]);
    let server = server_for(&mock).await;
    let result = server
        .tokenspot_place_order(Parameters(limit_buy(None)))
        .await
        .expect("tool must not protocol-fail");
    assert!(
        matches!(result, Json::Error(_)),
        "upstream 500 must surface as an in-band error"
    );
    assert_eq!(
        mock.request_count("/spot/order"),
        1,
        "retryable-class 500s + no client_order_id: the idempotency guard is what stops the retry"
    );
}

#[tokio::test]
async fn place_order_with_client_order_id_retries_to_success() {
    let mock = MockTokenSpot::start().await;
    mock.push_sequence(
        "/spot/order",
        vec![
            Blueprint::gateway(500),
            Blueprint::gateway(500),
            Blueprint::ok(
                r#"{"id":"468","client_order_id":"7055855","symbol":"solisk","remaining_volume":"9.4","executed_volume":"0.8","volume":4,"side":"buy","type":"limit","status":"partially_filled","price":712,"funds_received":"0.5","funds_fee":"0.3","trades_count":6,"avg_price":1,"executed_amount":"0.7","quote_amount":"0.1","created_at":"2025-10-16T12:48:34Z","updated_at":"2025-10-16T12:48:34Z"}"#,
            ),
        ],
    );
    let server = server_for(&mock).await;
    let result = server
        .tokenspot_place_order(Parameters(limit_buy(Some("7055855"))))
        .await
        .expect("ok");
    assert_eq!(
        mock.request_count("/spot/order"),
        3,
        "idempotent POST retries transient failures"
    );
    let Json::Output(v) = result else {
        panic!("expected the happy path after retries");
    };
    // The docs' own numeric volume/price shape flows through the whole tool path.
    assert_eq!(v.0.volume, "4");
    assert_eq!(v.0.price, "712");
}

// ===== place_order: client-side guards fire before any HTTP =====

/// The deliberate half of the retry contract: a well-formed TokenSpot envelope on a
/// 5xx status means the API answered deliberately (application-level error) — the
/// client surfaces it without retrying, even on an idempotent request. Only
/// infrastructure-style failures (non-JSON bodies → synthesized `HTTP 5xx` codes,
/// `Blueprint::gateway`) are transient and retried.
#[tokio::test]
async fn place_order_api_envelope_on_500_is_deliberately_not_retried() {
    let mock = MockTokenSpot::start().await;
    mock.push_sequence("/spot/order", vec![Blueprint::status(500); 3]);
    let server = server_for(&mock).await;
    let result = server
        .tokenspot_place_order(Parameters(limit_buy(Some("7055855"))))
        .await
        .expect("tool must not protocol-fail");
    assert!(
        matches!(result, Json::Error(_)),
        "envelope 500 surfaces as an in-band Api error"
    );
    assert_eq!(
        mock.request_count("/spot/order"),
        1,
        "an envelope error is a deliberate answer, not a transient failure"
    );
}

#[tokio::test]
async fn place_order_limit_without_price_rejected_before_http() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    let mut params = limit_buy(None);
    params.price = None;
    let err = server
        .tokenspot_place_order(Parameters(params))
        .await
        .err()
        .expect("limit without price is rejected before HTTP");
    assert!(err.to_string().contains("Price is required"));
    assert_eq!(mock.request_count("/spot/order"), 0, "no upstream call");
}

#[tokio::test]
async fn place_order_limit_buy_base_unit_rejected_before_http() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    let mut params = limit_buy(None);
    params.volume_unit = VolumeUnit::Base;
    let err = server
        .tokenspot_place_order(Parameters(params))
        .await
        .err()
        .expect("limit buy with base volume is rejected before HTTP");
    assert!(err.to_string().contains("volume_unit"));
    assert_eq!(mock.request_count("/spot/order"), 0, "no upstream call");
}

// ===== cancels: idempotent POSTs retry =====

#[tokio::test]
async fn cancel_order_retries_idempotent_post_on_500() {
    let mock = MockTokenSpot::start().await;
    mock.push_sequence(
        "/spot/cancel_order",
        vec![
            Blueprint::gateway(500),
            Blueprint::gateway(500),
            Blueprint::ok(
                r#"{"id":"468","symbol":"btcusdt","remaining_volume":"0","executed_volume":"1","volume":"1","side":"buy","type":"limit","status":"canceled","price":"65000","funds_received":"65","funds_fee":"0.065","trades_count":1,"avg_price":"65000","executed_amount":"1","quote_amount":"65000","created_at":"2025-10-16T12:48:34Z","updated_at":"2025-10-16T12:50:00Z"}"#,
            ),
        ],
    );
    let server = server_for(&mock).await;
    let result = server
        .tokenspot_cancel_order(Parameters(OrderIdParams {
            id: Some("4766".into()),
            client_order_id: None,
        }))
        .await
        .expect("ok");
    assert!(matches!(result, Json::Output(_)), "succeeds on 3rd attempt");
    assert_eq!(mock.request_count("/spot/cancel_order"), 3);
    let pairs = form_pairs(&mock.last_request().body);
    assert!(pairs.contains(&("id".into(), "4766".into())));
}

#[tokio::test]
async fn cancel_all_forwards_filters_and_returns_order_array() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    let result = server
        .tokenspot_cancel_all_orders(Parameters(CancelAllParams {
            symbol: Some("ltcxbc".into()),
            currency: None,
            side: Some(OrderSide::Sell),
        }))
        .await
        .expect("ok");
    let pairs = form_pairs(&mock.last_request().body);
    assert!(pairs.contains(&("symbol".into(), "ltcxbc".into())));
    assert!(pairs.contains(&("side".into(), "sell".into())), "Display form");
    let Json::Output(v) = result else {
        panic!("expected orders array");
    };
    assert_eq!(v.0.orders.len(), 2);
    assert!(matches!(v.0.orders[0].side, OrderSide::Sell), "ask -> Sell");
    assert!(matches!(v.0.orders[1].side, OrderSide::Buy), "bid -> Buy");
}

// ===== create_withdrawal: full body, masking, and the burn guard =====

#[tokio::test]
async fn create_withdrawal_posts_full_body_and_masks_response_address() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    let result = server
        .tokenspot_create_withdrawal(Parameters(CreateWithdrawalParams {
            currency: "usdt".into(),
            amount: "4".into(),
            // BIP-173 test vector — publicly documented, format-valid, nobody's funds.
            address: "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4".into(),
            chain: "bitcoin".into(),
            memo: Some("dest-123".into()),
        }))
        .await
        .expect("ok");
    let req = mock.last_request();
    assert_eq!(req.path, "/withdraw/coin/create");
    assert_eq!(
        form_pairs(&req.body),
        vec![
            ("address".into(), "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4".into()),
            ("amount".into(), "4".into()),
            ("chain".into(), "bitcoin".into()),
            ("currency".into(), "usdt".into()),
            ("memo".into(), "dest-123".into()),
        ]
    );
    let Json::Output(v) = result else {
        panic!("expected the happy path");
    };
    assert_eq!(v.0.address.as_deref(), Some("TJGd...zsw"), "crypto masking");
    assert!(
        v.0.masking_note
            .as_deref()
            .is_some_and(|n| n.contains("EXCHANGE_MASK_ADDRESSES=false")),
        "withdrawal response carries the disclosure (and says the SUBMITTED address was full)"
    );
}

#[tokio::test]
async fn create_withdrawal_rejects_burn_address_before_http() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    let err = server
        .tokenspot_create_withdrawal(Parameters(CreateWithdrawalParams {
            currency: "usdt".into(),
            amount: "4".into(),
            address: TRON_BURN_SAMPLE_ADDRESS.into(),
            chain: "tron".into(),
            memo: None,
        }))
        .await
        .err()
        .expect("burn sample must be rejected before HTTP");
    assert!(err.to_string().contains("burn"), "names the guard");
    assert_eq!(mock.request_count("/withdraw/coin/create"), 0);
}

// ===== codes: create masks, redeem/cancel forward verbatim =====

#[tokio::test]
async fn create_code_refuses_under_default_masking_before_http() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    // Integration binaries share the OnceLock/override cache — this suite
    // runs under the default (masking ON) precondition, exactly the state
    // the gate must refuse under.
    let err = server
        .tokenspot_create_code(Parameters(CreateCodeParams {
            currency: "huf".into(),
            amount: "20.4992".into(),
            client_id: None,
        }))
        .await
        .err()
        .expect("masked code creation must be refused before any HTTP");
    let msg = err.to_string();
    assert!(msg.contains("EXCHANGE_MASK_CODES=false"), "names the opt-out: {msg}");
    assert!(msg.contains("blocked while code masking"), "names the condition: {msg}");
    // The funds-first proof: the mock never sees the request — no funds are
    // committed to a code that would be irrecoverable.
    assert_eq!(mock.request_count("/code/create"), 0);
}

#[tokio::test]
async fn deposit_code_forwards_code_and_returns_verbatim() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    let result = server
        .tokenspot_deposit_code(Parameters(CodeStringParams {
            code: "ABC123XYZ9".into(),
        }))
        .await
        .expect("ok");
    assert_eq!(
        form_pairs(&mock.last_request().body),
        vec![("code".into(), "ABC123XYZ9".into())]
    );
    let Json::Output(v) = result else {
        panic!("expected the happy path");
    };
    // Reads return codes verbatim (deliberate — owners must be able to redeem).
    assert_eq!(v.0.code, "TS-AAAA-BBBB-CCCC-DDDD");
    assert!(
        v.0.masking_note
            .as_deref()
            .is_some_and(|n| n.contains("EXCHANGE_MASK_PII=false")),
        "redeem carries the client_id disclosure"
    );
}

#[tokio::test]
async fn cancel_code_posts_id_only() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    server
        .tokenspot_cancel_code(Parameters(CodeIdParams { id: "999".into() }))
        .await
        .expect("ok");
    assert_eq!(form_pairs(&mock.last_request().body), vec![("id".into(), "999".into())]);
}

// ===== deposit address create =====

#[tokio::test]
async fn create_deposit_address_posts_pair_and_masks_address() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    let result = server
        .tokenspot_create_deposit_address(Parameters(CreateDepositAddressParams {
            currency: "usdt".into(),
            chain: "tron".into(),
        }))
        .await
        .expect("ok");
    assert_eq!(
        form_pairs(&mock.last_request().body),
        vec![("chain".into(), "tron".into()), ("currency".into(), "usdt".into()),]
    );
    let Json::Output(v) = result else {
        panic!("expected the happy path");
    };
    assert_eq!(v.0.address.as_deref(), Some("TJGd...zsw"));
    assert!(
        v.0.masking_note
            .as_deref()
            .is_some_and(|n| n.contains("cannot be used for a deposit")),
        "created deposit address carries the action-blocked disclosure: {:?}",
        v.0.masking_note
    );
}
