//! `EXCHANGE_MASK_PII` — default-on personal-data masking over the mock
//! upstream (the PII companion to the address/code masking pinned in
//! `destructive_tools_tests.rs`). Field set verified against
//! api-docs.tokenspot.com:
//! email + nickname (/account/info), name + network_mask (/account/api_key),
//! client_id (all five /code/* endpoints).
//!
//! The flag's OFF path, near-miss env semantics, and address-flag
//! independence are unit-tested in `src/utils/pii_masker.rs` — integration
//! binaries share the OnceLock-cached read, so the env var is never toggled
//! here (the suite asserts the default-on precondition instead, mirroring the
//! address-masking "env-pinned" convention).

mod common;

use common::mock_upstream::MockTokenSpot;
use rmcp::handler::server::wrapper::Parameters;
use single_tenant_crypto_exchange_mcp_server::client::TokenSpotClient;
use single_tenant_crypto_exchange_mcp_server::mcp_tools::TokenSpotServer;
use single_tenant_crypto_exchange_mcp_server::mcp_tools::params::{CodeHistoryParams, CodeIdParams, CodeStringParams};
use single_tenant_crypto_exchange_mcp_server::utils::pii_masker::pii_masking_enabled;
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

/// The whole suite assumes the secure default; fail loudly (with the reason)
/// if the developer's environment exports EXCHANGE_MASK_PII.
fn assert_default_on() {
    assert!(
        pii_masking_enabled(),
        "this suite requires EXCHANGE_MASK_PII unset/true in the environment"
    );
}

#[tokio::test]
async fn account_info_masks_email_and_nickname_by_default() {
    assert_default_on();
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;

    let Json::Output(v) = server.tokenspot_get_account_info().await.expect("happy path") else {
        panic!("expected Output")
    };
    assert_eq!(v.0.email, "u***@***.test", "first local char + TLD only");
    assert_eq!(v.0.nickname.as_deref(), Some("F***"), "first char + stars");
    // uid stays operational (deliberate — signing identity, see pii_masker docs).
    assert_eq!(v.0.uid, KEY);
    // Non-PII fields pass through untouched.
    assert_eq!(v.0.balances[0].balance, "1499.2675");
    assert!(v.0.trading_permitted);
    assert!(
        v.0.masking_note
            .as_deref()
            .is_some_and(|n| n.contains("EXCHANGE_MASK_PII=false")),
        "account info carries the PII disclosure: {:?}",
        v.0.masking_note
    );
}

#[tokio::test]
async fn api_key_info_masks_name_and_network_mask_by_default() {
    assert_default_on();
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;

    let Json::Output(v) = server.tokenspot_get_api_key_info().await.expect("happy path") else {
        panic!("expected Output")
    };
    assert_eq!(v.0.name, "L***", "label keeps its first char only");
    // Dual-stack docs shape: addresses hidden, prefix lengths preserved.
    assert_eq!(v.0.network_mask, "***/24,***/125");
    assert_eq!(v.0.uid, KEY, "uid is the operational signing identity");
    assert!(v.0.withdrawals_permitted);
    assert!(
        v.0.masking_note
            .as_deref()
            .is_some_and(|n| n.contains("EXCHANGE_MASK_PII=false")),
        "api key info carries the PII disclosure"
    );
}

#[tokio::test]
async fn code_read_tools_mask_client_id_by_default() {
    assert_default_on();
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;

    // Details (GET /code/details — fixture CODE, client_id 59262577580).
    let Json::Output(v) = server
        .tokenspot_get_code_details(Parameters(CodeIdParams {
            id: "CODE0000000001".to_string(),
        }))
        .await
        .expect("happy path")
    else {
        panic!("expected Output")
    };
    assert_eq!(v.0.client_id.as_deref(), Some("59...80"), "first2...last2");
    // `code` stays verbatim on reads (EXCHANGE_MASK_ADDRESSES asymmetry).
    assert_eq!(v.0.code, "TS-AAAA-BBBB-CCCC-DDDD");
    assert!(
        v.0.masking_note
            .as_deref()
            .is_some_and(|n| n.contains("EXCHANGE_MASK_PII=false")),
        "code details carry the client_id disclosure"
    );

    // Deposit (POST /code/deposit — same fixture shape).
    let Json::Output(v) = server
        .tokenspot_deposit_code(Parameters(CodeStringParams {
            code: "TS-AAAA-BBBB-CCCC-DDDD".to_string(),
        }))
        .await
        .expect("happy path")
    else {
        panic!("expected Output")
    };
    assert_eq!(v.0.client_id.as_deref(), Some("59...80"));

    // Cancel (POST /code/cancel, idempotent-retry path).
    let Json::Output(v) = server
        .tokenspot_cancel_code(Parameters(CodeIdParams {
            id: "CODE0000000001".to_string(),
        }))
        .await
        .expect("happy path")
    else {
        panic!("expected Output")
    };
    assert_eq!(v.0.client_id.as_deref(), Some("59...80"));
}

#[tokio::test]
async fn code_history_masks_every_client_id() {
    assert_default_on();
    let mock = MockTokenSpot::start().await;
    let server = server_for(&mock).await;

    let Json::Output(v) = server
        .tokenspot_get_code_history(Parameters(CodeHistoryParams::default()))
        .await
        .expect("happy path")
    else {
        panic!("expected Output")
    };
    assert_eq!(v.0.codes.len(), 2, "fixture carries two entries");
    assert_eq!(v.0.codes[0].client_id.as_deref(), Some("59...80"));
    assert_eq!(v.0.codes[1].client_id.as_deref(), Some("86...54"));
    // The second fixture entry's code arrives PRE-MASKED from the API
    // (docs: view/history responses mask the code server-side) — and must
    // survive the PII layer untouched (different flag, different field).
    assert_eq!(v.0.codes[1].code, "PEDCZ***************");
}

// (The create_code PII case is covered by the refusal suites: the tool
// now REFUSES under the default masking this suite pins (funds-first — a
// masked code is irrecoverable; see destructive_tools_tests and the
// mcp_tools::codes unit pair for the gate proofs). Its client_id masking
// coverage survives in the read/redeem/cancel cases above.)
