//! The client's retry machinery over real HTTP, driven directly on
//! `TokenSpotClient` (no tool layer). Uses `Blueprint::gateway` for transient
//! failure classes (non-JSON bodies → synthesized retryable `HTTP 5xx`/`429`
//! codes) and `Blueprint::status` envelopes for deliberate application errors.

mod common;
use common::fixtures::{self, Blueprint};
use common::mock_upstream::MockTokenSpot;
use single_tenant_crypto_exchange_mcp_server::client::{ClientError, TokenSpotClient};
use single_tenant_crypto_exchange_mcp_server::types::{Balance, Market};

const KEY: &str = "test-key-uid";
/// >=32 bytes so `sign()` actually executes on every attempt.
const SECRET: &str = "0123456789abcdef0123456789abcdef";

fn client_for(mock: &MockTokenSpot) -> TokenSpotClient {
    TokenSpotClient::with_base_url(mock.base_url.clone(), KEY.into(), SECRET.into())
}

#[tokio::test]
async fn public_get_retries_gateway_5xx_then_succeeds() {
    let mock = MockTokenSpot::start().await;
    mock.push_sequence(
        "/markets",
        vec![
            Blueprint::gateway(500),
            Blueprint::gateway(500),
            fixtures::route("/markets"),
        ],
    );
    let client = client_for(&mock);
    let markets: Vec<Market> = client.public_get("/markets", &[]).await.expect("3rd attempt succeeds");
    assert!(!markets.is_empty());
    assert_eq!(mock.request_count("/markets"), 3, "500ms + 1s backoff, then success");
}

#[tokio::test]
async fn public_get_retries_429_then_succeeds() {
    let mock = MockTokenSpot::start().await;
    mock.push_sequence("/markets", vec![Blueprint::gateway(429), fixtures::route("/markets")]);
    let client = client_for(&mock);
    let markets: Vec<Market> = client.public_get("/markets", &[]).await.expect("2nd attempt succeeds");
    assert!(!markets.is_empty());
    assert_eq!(mock.request_count("/markets"), 2, "synthesized HTTP 429 is retryable");
}

#[tokio::test]
async fn public_get_envelope_400_fails_fast_without_retry() {
    let mock = MockTokenSpot::start().await;
    mock.push_sequence("/markets", vec![Blueprint::status(400)]);
    let client = client_for(&mock);
    let err = client
        .public_get::<Vec<Market>>("/markets", &[])
        .await
        .expect_err("envelope 400 is an error");
    match err {
        ClientError::Api { code, .. } => assert_eq!(code, "scripted.error", "envelope code preserved"),
        other => panic!("expected Api error, got {other:?}"),
    }
    assert_eq!(mock.request_count("/markets"), 1, "4xx is never retried");
}

#[tokio::test]
async fn exhausted_retries_annotate_attempts_in_terminal_error() {
    let mock = MockTokenSpot::start().await;
    mock.push_sequence("/markets", vec![Blueprint::gateway(500); 3]);
    let client = client_for(&mock);
    let err = client
        .public_get::<Vec<Market>>("/markets", &[])
        .await
        .expect_err("all attempts fail");
    assert_eq!(
        mock.request_count("/markets"),
        3,
        "default policy: 2 retries after the first attempt"
    );
    let msg = err.to_string();
    assert!(
        msg.contains("3 attempt(s)"),
        "correlation/attempts context present: {msg}"
    );
    assert!(
        msg.contains("HTTP 500"),
        "synthesized code carried into the terminal error: {msg}"
    );
}

#[tokio::test]
async fn private_get_signs_each_retry_attempt_freshly() {
    let mock = MockTokenSpot::start().await;
    mock.push_sequence(
        "/asset/balance_list",
        vec![Blueprint::gateway(500), fixtures::route("/asset/balance_list")],
    );
    let client = client_for(&mock);
    let balances: Vec<Balance> = client
        .private_get("/asset/balance_list", &[])
        .await
        .expect("2nd attempt succeeds");
    assert_eq!(balances.len(), 2);
    let requests = mock.requests_for("/asset/balance_list");
    assert_eq!(requests.len(), 2);
    let ts: Vec<_> = requests
        .iter()
        .map(|r| r.header("ts-api-timestamp").to_string())
        .collect();
    // A long-pinned property, finally observable: signatures are recomputed with a
    // fresh timestamp inside each retry — never replayed across attempts.
    assert_ne!(ts[0], ts[1], "each attempt carries a fresh TS-API-TIMESTAMP");
    assert!(ts.iter().all(|t| t.len() == 13), "ms-epoch form on every attempt");
    assert!(
        requests.iter().all(|r| r.header("ts-api-sign").len() == 64),
        "every attempt is fully signed"
    );
}
