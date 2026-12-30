//! Private (auth-required) read tools over the centralized mock upstream
//! (mock upstream), including the signing-contract suite: the
//! docs' HMAC formula recomputed INDEPENDENTLY (raw hmac/sha2 crates), so any
//! drift between `auth_headers` and the documented formula fails CI here.

mod common;

use common::fixtures::Blueprint;
use common::mock_upstream::MockTokenSpot;
use hmac::{Hmac, KeyInit, Mac};
use rmcp::handler::server::wrapper::Parameters;
use sha2::Sha256;
use single_tenant_crypto_exchange_mcp_server::client::TokenSpotClient;
use single_tenant_crypto_exchange_mcp_server::mcp_tools::TokenSpotServer;
use single_tenant_crypto_exchange_mcp_server::mcp_tools::params::{
    ActiveAddressParams, CodeHistoryParams, CodeIdParams, CreateWithdrawalParams, CurrencyParams,
    DepositAddressHistoryParams, DepositAddressIdParams, DepositHistoryParams, DepositInfoParams, FiatMethodsParams,
    MyTradesParams, OrderHistoryParams, OrderIdParams, PaginationParams, WithdrawalHistoryParams, WithdrawalIdParams,
};
use single_tenant_crypto_exchange_mcp_server::types::{DepositType, FiatDirection, OrderSide, OrderStatus};
use single_tenant_crypto_exchange_mcp_server::utils::tool_output::Json;

type HmacSha256 = Hmac<Sha256>;

const KEY: &str = "test-key-uid";
/// ≥32 bytes so `sign()` actually executes — shorter dummies silently skip the HMAC paths.
const SECRET: &str = "0123456789abcdef0123456789abcdef";

async fn server_for(mock: &MockTokenSpot) -> TokenSpotServer {
    TokenSpotServer::from_client(TokenSpotClient::with_base_url(
        mock.base_url.clone(),
        KEY.to_string(),
        SECRET.to_string(),
    ))
}

// ── The signing contract ─────────────────────────────────────────────

#[tokio::test]
async fn get_balance_sends_fully_signed_headers() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;

    server
        .tokenspot_get_balance(Parameters(CurrencyParams {
            currency: "usdt".to_string(),
        }))
        .await
        .expect("happy path");
    let req = mock.last_request();
    assert_eq!(req.method, "GET");
    assert_eq!(req.header("ts-api-api-key"), KEY);
    assert_eq!(
        req.header("ts-api-recv-window"),
        "100000",
        "default recv window, no env read"
    );
    assert_eq!(req.header("ts-api-timestamp").len(), 13, "ms-epoch timestamp");
    let sign = req.header("ts-api-sign");
    assert_eq!(sign.len(), 64, "HMAC-SHA256 as hex");
    assert!(
        sign.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
        "signature must be lowercase hex: {sign}"
    );
}

#[tokio::test]
async fn get_balance_signature_matches_docs_formula_recomputed() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;

    server
        .tokenspot_get_balance(Parameters(CurrencyParams {
            currency: "usdt".to_string(),
        }))
        .await
        .expect("happy path");
    let req = mock.last_request();
    // SIGN = HMAC-SHA256(TIMESTAMP + KEY_UID + RECV_WINDOW + PAYLOAD, SECRET)
    // with PAYLOAD = the urlencoded query — recomputed with the raw crates,
    // NOT via the server's own build_signature, so auth_headers drift fails here.
    let mut mac = HmacSha256::new_from_slice(SECRET.as_bytes()).expect("32-byte test secret");
    mac.update(format!("{}{}{}{}", req.header("ts-api-timestamp"), KEY, "100000", req.query).as_bytes());
    assert_eq!(
        hex::encode(mac.finalize().into_bytes()),
        req.header("ts-api-sign"),
        "signature must match the documented formula over the recorded request"
    );
}

// ── Account reads ────────────────────────────────────────────────────

#[tokio::test]
async fn get_api_key_info_forwards_uid_in_query() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;

    let Json::Output(v) = server.tokenspot_get_api_key_info().await.expect("happy path") else {
        panic!("expected Output")
    };
    assert_eq!(v.0.uid, KEY);
    assert!(v.0.withdrawals_permitted);
    assert!(
        mock.last_request().query.contains("uid=test-key-uid"),
        "query: {}",
        mock.last_request().query
    );
}

#[tokio::test]
async fn get_account_info_returns_balances() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;

    let Json::Output(v) = server.tokenspot_get_account_info().await.expect("happy path") else {
        panic!("expected Output")
    };
    // PII masking is default-ON: the email arrives masked (raw passthrough
    // and flag semantics live in tests/pii_masking_tests.rs + pii_masker units).
    assert_eq!(v.0.email, "u***@***.test");
    assert_eq!(v.0.nickname.as_deref(), Some("F***"));
    assert_eq!(v.0.balances[0].balance, "1499.2675", "decimal strings pass through");
    // Per-rail withdrawal permissions ride through the full tool path,
    // each mapped to its OWN field (distinct fixture values catch swaps).
    assert_eq!(v.0.coin_withdrawals_permitted, Some(false));
    assert_eq!(v.0.fiat_withdrawals_permitted, Some(true));
    assert!(v.0.trading_permitted);
}

#[tokio::test]
async fn get_balance_list_lists_all_currencies() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;

    let Json::Output(v) = server.tokenspot_get_balance_list().await.expect("happy path") else {
        panic!("expected Output")
    };
    assert_eq!(v.0.balances.len(), 2);
    assert_eq!(v.0.balances[0].currency, "usdt");
}

#[tokio::test]
async fn get_fiat_methods_returns_numeric_catalog_ids() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    let params = FiatMethodsParams {
        currency: "usd".to_string(),
        direction: Some(FiatDirection::Deposit),
    };

    let Json::Output(v) = server
        .tokenspot_get_fiat_methods(Parameters(params))
        .await
        .expect("happy path")
    else {
        panic!("expected Output")
    };
    // Catalog ids stay NUMERIC by the documented id boundary rule.
    assert_eq!(v.0.methods[0].id, 1);
    assert_eq!(v.0.methods[0].currency, "usd");
    let q = mock.last_request().query;
    assert!(q.contains("currency=usd"), "query: {q}");
    assert!(q.contains("direction=deposit"), "query: {q}");
}

// ── Trading reads ────────────────────────────────────────────────────

#[tokio::test]
async fn get_my_trades_passes_hex_order_id_opaque() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    let params = MyTradesParams {
        symbol: Some("btcusdt".to_string()),
        pagination: PaginationParams::default(),
    };

    let Json::Output(v) = server
        .tokenspot_get_my_trades(Parameters(params))
        .await
        .expect("happy path")
    else {
        panic!("expected Output")
    };
    assert_eq!(
        v.0.trades[0].order_id, "DEADBEEF000001",
        "hex order ids pass through opaque"
    );
    assert!(v.0.trades[0].is_maker);
    assert!(
        matches!(v.0.trades[0].side, OrderSide::Buy),
        "the 'bid' wire alias deserializes to Buy"
    );
}

#[tokio::test]
async fn get_order_history_parses_decimal_string_trades_count() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    let params = OrderHistoryParams {
        symbol: "btcusdt".to_string(),
        status: None,
        pagination: PaginationParams::default(),
    };

    let Json::Output(v) = server
        .tokenspot_get_order_history(Parameters(params))
        .await
        .expect("happy path")
    else {
        panic!("expected Output")
    };
    assert_eq!(v.0.orders[0].trades_count, 1, "drift row: \"1.0\" string → i64 1");
    assert!(matches!(v.0.orders[0].status, OrderStatus::Filled));
    assert_eq!(v.0.orders[0].avg_price.to_string(), "65000.50");
}

#[tokio::test]
async fn get_order_info_returns_order_by_string_id() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    let params = OrderIdParams {
        id: Some("B1C5F3FFA1B23C".to_string()),
        client_order_id: None,
    };

    let Json::Output(v) = server
        .tokenspot_get_order_info(Parameters(params))
        .await
        .expect("happy path")
    else {
        panic!("expected Output")
    };
    assert_eq!(v.0.id, "B1C5F3FFA1B23C");
    assert!(
        mock.last_request().query.contains("id=B1C5F3FFA1B23C"),
        "query: {}",
        mock.last_request().query
    );
}

// ── Deposit reads (masking + numeric block metadata) ────────────────

#[tokio::test]
async fn get_deposit_address_forwards_hex_id_verbatim_and_masks_address() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;

    let Json::Output(v) = server
        .tokenspot_get_deposit_address(Parameters(DepositAddressIdParams {
            id: "D56CD78863490A".to_string(),
        }))
        .await
        .expect("happy path")
    else {
        panic!("expected Output")
    };
    assert_eq!(v.0.id, "D56CD78863490A", "hex id verbatim");
    // Live-confirmed shape: /deposit_address/info returns NO currency field
    // (history and last do) — the Option exists for exactly this endpoint.
    assert!(v.0.currency.is_none(), "/info omits currency; got: {:?}", v.0.currency);
    assert_eq!(
        v.0.address.as_deref(),
        Some("TJGd...zsw"),
        "crypto masking first4...last3"
    );
    assert!(
        v.0.masking_note
            .as_deref()
            .is_some_and(|n| n.contains("EXCHANGE_MASK_ADDRESSES=false")),
        "single-address fetch carries the disclosure: {:?}",
        v.0.masking_note
    );
    assert!(
        mock.last_request().query.contains("id=D56CD78863490A"),
        "the id reaches the API in the exact form it issued it — no base conversion. Query: {}",
        mock.last_request().query
    );
}

/// A numeric id (the docs' example form) is forwarded verbatim too — the
/// param stringifies numbers, it never converts between bases.
#[tokio::test]
async fn get_deposit_address_forwards_numeric_id_verbatim() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;

    let Json::Output(_v) = server
        .tokenspot_get_deposit_address(Parameters(DepositAddressIdParams { id: "123".to_string() }))
        .await
        .expect("happy path")
    else {
        panic!("expected Output")
    };
    assert!(
        mock.last_request().query.contains("id=123"),
        "numeric id forwarded as-is. Query: {}",
        mock.last_request().query
    );
}

#[tokio::test]
async fn get_deposit_addresses_masks_and_keeps_hex_ids() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;

    let Json::Output(v) = server
        .tokenspot_get_deposit_addresses(Parameters(DepositAddressHistoryParams {
            chain: None,
            currency: Some("usdt".to_string()),
        }))
        .await
        .expect("happy path")
    else {
        panic!("expected Output")
    };
    assert_eq!(v.0.addresses.len(), 2);
    assert_eq!(v.0.addresses[0].address.as_deref(), Some("TJGd...zsw"));
    assert_eq!(v.0.addresses[1].address.as_deref(), Some("0x61...88a"));
    assert_eq!(v.0.addresses[1].id, "87F989FB59447E");
    // One disclosure per response: names the flag, explains masked ≠ usable.
    let note =
        v.0.masking_note
            .as_deref()
            .expect("list carries the masking disclosure");
    assert!(note.contains("EXCHANGE_MASK_ADDRESSES=false"), "note: {note}");
    assert!(note.contains("cannot be used for deposits"), "note: {note}");
}

#[tokio::test]
async fn get_active_address_forwards_chain_and_currency() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    let params = ActiveAddressParams {
        chain: "tron".to_string(),
        currency: "usdt".to_string(),
    };

    let Json::Output(v) = server
        .tokenspot_get_active_address(Parameters(params))
        .await
        .expect("happy path")
    else {
        panic!("expected Output")
    };
    assert_eq!(v.0.address.as_deref(), Some("TJGd...zsw"));
    let q = mock.last_request().query;
    assert!(q.contains("chain=tron") && q.contains("currency=usdt"), "query: {q}");
}

#[tokio::test]
async fn get_deposit_history_masks_type_aware_and_parses_numeric_blocks() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;

    let Json::Output(v) = server
        .tokenspot_get_deposit_history(Parameters(DepositHistoryParams::default()))
        .await
        .expect("happy path")
    else {
        panic!("expected Output")
    };
    let coin = &v.0.deposits[0];
    assert!(matches!(coin.deposit_type, DepositType::Coin));
    assert_eq!(coin.address.as_deref(), Some("TJGd...zsw"), "crypto address masked 4+3");
    assert_eq!(coin.txid.as_deref(), Some("0xab...def"), "txid always masked");
    assert_eq!(
        coin.block_number.as_deref(),
        Some("82805402"),
        "drift row: numeric block → string"
    );
    assert_eq!(
        coin.confirmations.as_deref(),
        Some("82240449"),
        "drift row: numeric confirmations → string"
    );
    let fiat = &v.0.deposits[1];
    assert!(matches!(fiat.deposit_type, DepositType::Fiat));
    assert_eq!(
        fiat.address.as_deref(),
        Some("411111...1111"),
        "fiat address masked 6+4 (PCI-DSS)"
    );
    assert!(
        v.0.masking_note
            .as_deref()
            .is_some_and(|n| n.contains("EXCHANGE_MASK_ADDRESSES=false")),
        "history list carries the per-response disclosure: {:?}",
        v.0.masking_note
    );
}

#[tokio::test]
async fn get_deposit_info_by_txid_parses_numeric_block_metadata() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;
    let params = DepositInfoParams {
        id: None,
        txid: Some("0xabc123def4567890abc123def4567890abc123def".to_string()),
    };

    let Json::Output(v) = server
        .tokenspot_get_deposit_info(Parameters(params))
        .await
        .expect("happy path")
    else {
        panic!("expected Output")
    };
    assert_eq!(v.0.status, "succeed");
    assert_eq!(v.0.confirmations.as_deref(), Some("82240449"));
    assert_eq!(v.0.address.as_deref(), Some("TJGd...zsw"));
    assert!(
        v.0.masking_note
            .as_deref()
            .is_some_and(|n| n.contains("EXCHANGE_MASK_ADDRESSES=false")),
        "single-deposit fetch carries the disclosure"
    );
    assert!(
        mock.last_request().query.contains("txid=0xabc123"),
        "query: {}",
        mock.last_request().query
    );
}

// ── Withdrawal reads (address masking) ───────────────────────────────

#[tokio::test]
async fn get_withdrawal_history_masks_addresses() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;

    let Json::Output(v) = server
        .tokenspot_get_withdrawal_history(Parameters(WithdrawalHistoryParams::default()))
        .await
        .expect("happy path")
    else {
        panic!("expected Output")
    };
    let w = &v.0.withdrawals[0];
    assert_eq!(w.address.as_deref(), Some("TJGd...zsw"), "crypto masking 4+3");
    assert_eq!(w.block_number.as_deref(), Some("82805500"), "numeric block → string");
    assert!(
        v.0.masking_note
            .as_deref()
            .is_some_and(|n| n.contains("EXCHANGE_MASK_ADDRESSES=false")),
        "withdrawal history carries the per-response disclosure"
    );
}

#[tokio::test]
async fn get_withdrawal_info_by_id_masks_address() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;

    let Json::Output(v) = server
        .tokenspot_get_withdrawal_info(Parameters(WithdrawalIdParams {
            id: "FEEDFACE000001".to_string(),
        }))
        .await
        .expect("happy path")
    else {
        panic!("expected Output")
    };
    assert_eq!(v.0.id, "FEEDFACE000001");
    assert_eq!(v.0.address.as_deref(), Some("TJGd...zsw"));
    assert_eq!(v.0.status, "succeed");
    assert!(
        v.0.masking_note
            .as_deref()
            .is_some_and(|n| n.contains("EXCHANGE_MASK_ADDRESSES=false")),
        "withdrawal info carries the disclosure"
    );
}

/// Form bodies are order-insensitive at the HTTP layer — compare as sorted pairs.
fn form_pairs(body: &str) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = serde_urlencoded::from_str(body).expect("form body");
    pairs.sort();
    pairs
}

// ── Withdrawal create (amount-semantics drift) ──────
// Wire truth (README drift row, `Withdrawal.amount`): the exchange records
// `amount` = requested net + fee and debits that total; the requested net is
// not echoed anywhere. The client passes the net through verbatim and
// surfaces the wire total without rewriting it.
#[tokio::test]
async fn create_withdrawal_passes_net_amount_and_surfaces_wire_total() {
    let mock = MockTokenSpot::start().await;
    mock.set_override(
        "/withdraw/coin/create",
        Blueprint::ok(
            r#"{"id":"CAFEBABE0123AB","currency":"usdt","amount":"3055.0","fee":"2.0","address":"T9yD14Nj9j7xAB4dbGeiX9h8unkKLxmGkn","status":"submitted","chain":"tron","memo":"","block_number":null,"txid":null,"completed_at":null,"created_at":"2026-12-03T04:44:03Z","updated_at":"2026-12-03T04:44:03Z"}"#,
        ),
    );
    let server = server_for(&mock).await;
    let Json::Output(v) = server
        .tokenspot_create_withdrawal(Parameters(CreateWithdrawalParams {
            currency: "usdt".to_string(),
            chain: "tron".to_string(),
            amount: "3053".to_string(),
            address: "T9yD14Nj9j7xAB4dbGeiX9h8unkKLxmGkn".to_string(),
            memo: None,
        }))
        .await
        .expect("happy path")
    else {
        panic!("expected Output")
    };
    assert_eq!(v.0.amount, "3055.0", "wire total (net + fee) is surfaced verbatim");
    assert_eq!(v.0.fee, "2.0", "fee rides through as recorded");
    assert_eq!(v.0.status, "submitted");
    // Exact-form body: the request carries the NET amount as an exact pair —
    // the client never rewrites it (the exchange adds the fee itself).
    let req = mock.last_request();
    assert_eq!(req.method, "POST");
    assert_eq!(req.path, "/withdraw/coin/create");
    let pairs = form_pairs(&req.body);
    assert!(
        pairs.contains(&("amount".into(), "3053".into())),
        "request must carry the net amount=3053 as an exact pair, got: {pairs:?}"
    );
    assert_eq!(
        mock.request_count("/withdraw/coin/create"),
        1,
        "single attempt — destructive POSTs never retry blind"
    );
}
// ── Code reads ───────────────────────────────────────────────────────

#[tokio::test]
async fn get_code_fees_lists_currencies() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;

    let Json::Output(v) = server.tokenspot_get_code_fees().await.expect("happy path") else {
        panic!("expected Output")
    };
    assert_eq!(v.0.fees[0].currency, "usdt");
    assert_eq!(v.0.fees[0].withdraw_fee, "1.00");
}

#[tokio::test]
async fn get_code_details_returns_code_verbatim() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;

    let Json::Output(v) = server
        .tokenspot_get_code_details(Parameters(CodeIdParams {
            id: "CODE0000000001".to_string(),
        }))
        .await
        .expect("happy path")
    else {
        panic!("expected Output")
    };
    // Deliberate asymmetry, pinned: masking applies at CREATE time only —
    // reads return the code verbatim so the owner can still redeem it.
    assert_eq!(v.0.code, "TS-AAAA-BBBB-CCCC-DDDD");
    assert!(!v.0.used);
    assert!(
        v.0.masking_note
            .as_deref()
            .is_some_and(|n| n.contains("EXCHANGE_MASK_PII=false")),
        "code details carry the PII disclosure (client_id): {:?}",
        v.0.masking_note
    );
}

#[tokio::test]
async fn get_code_history_lists_codes() {
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;

    let Json::Output(v) = server
        .tokenspot_get_code_history(Parameters(CodeHistoryParams::default()))
        .await
        .expect("happy path")
    else {
        panic!("expected Output")
    };
    assert_eq!(v.0.codes[0].amount, "25.00");
    assert!(
        v.0.masking_note
            .as_deref()
            .is_some_and(|n| n.contains("EXCHANGE_MASK_PII=false")),
        "code history carries the per-response PII disclosure"
    );
}
