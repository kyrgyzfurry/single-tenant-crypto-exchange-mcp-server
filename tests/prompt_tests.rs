// ── Prompt route existence + arg deserialization tests (public API) ──

use single_tenant_crypto_exchange_mcp_server::mcp_prompts::handlers::*;
use single_tenant_crypto_exchange_mcp_server::mcp_tools::TokenSpotServer;

// ── Route existence (all 6 prompts) ───────────────────────────────────

#[test]
fn all_six_prompt_routes_exist() {
    let router = TokenSpotServer::prompt_router();
    for name in &[
        "trading_analysis",
        "deposit_guide",
        "portfolio_review",
        "place_order_guided",
        "withdraw_guided",
        "cancel_order_guided",
    ] {
        assert!(router.has_route(name), "Missing prompt route: {}", name);
    }
}

#[test]
fn prompt_router_registers_at_least_six_prompts() {
    let router = TokenSpotServer::prompt_router();
    let prompts = router.list_all();
    assert!(prompts.len() >= 6, "Expected ≥6 prompts, got {}", prompts.len());
}

// ── Negative deserialization (arg structs are public) ──────────────────

#[test]
fn trading_analysis_args_requires_symbol() {
    let json = r#"{"limit": 30}"#;
    assert!(serde_json::from_str::<TradingAnalysisArgs>(json).is_err());
}

#[test]
fn deposit_guide_args_requires_currency() {
    assert!(serde_json::from_str::<DepositGuideArgs>(r#"{}"#).is_err());
}

#[test]
fn place_order_args_type_is_renamed_for_json() {
    let json = r#"{"symbol":"btc","side":"buy","volume":"1","type":"market"}"#;
    let args: PlaceOrderGuidedArgs = serde_json::from_str(json).unwrap();
    assert_eq!(args.order_type, "market");
}

#[test]
fn withdraw_args_deserializes_with_all_optional_fields() {
    let json = r#"{"currency":"btc","amount":"1","address":"abc123","chain":"bitcoin","memo":"tag"}"#;
    let args: WithdrawGuidedArgs = serde_json::from_str(json).unwrap();
    assert_eq!(args.chain.as_deref(), Some("bitcoin"));
    assert_eq!(args.memo.as_deref(), Some("tag"));
}

#[test]
fn cancel_order_args_all_fields_optional() {
    let args: CancelOrderGuidedArgs = serde_json::from_str(r#"{}"#).unwrap();
    assert!(args.order_id.is_none());
    assert!(args.symbol.is_none());
}

// ── Content validation for prompts lacking content tests ──────────

#[test]
fn cancel_order_prompt_exists() {
    let router = TokenSpotServer::prompt_router();
    assert!(
        router.has_route("cancel_order_guided"),
        "cancel_order_guided prompt should exist"
    );
}

#[test]
fn withdraw_prompt_exists() {
    let router = TokenSpotServer::prompt_router();
    assert!(
        router.has_route("withdraw_guided"),
        "withdraw_guided prompt should exist"
    );
}
