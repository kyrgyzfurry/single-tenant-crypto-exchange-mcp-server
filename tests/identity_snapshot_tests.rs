//! Pins the COMPLETE LLM-visible MCP surface to `tests/common/identity_snapshot.json`.
//! Release guard: any accidental drift of a tool name, description, annotation,
//! schema, prompt, resource URI, `serverInfo`, or `instructions` string fails here
//! with a regenerate-and-review instruction — never silently. The fixture is
//! regenerated ONLY through the ignored generator test and hand-reviewed.

use rmcp::ServerHandler;
use serde_json::{Value, json};
use single_tenant_crypto_exchange_mcp_server::client::TokenSpotClient;
use single_tenant_crypto_exchange_mcp_server::mcp_tools::TokenSpotServer;

const SNAPSHOT: &str = include_str!("common/identity_snapshot.json");

/// Assemble the surface deterministically: sorted collections, both auth modes
/// (the `instructions` string embeds an authenticated/public segment). No network
/// is touched — `get_info` and the routers are pure.
async fn build_surface() -> Value {
    let authed = TokenSpotServer::from_client(TokenSpotClient::with_credentials(
        "test-key-uid".into(),
        "0123456789abcdef0123456789abcdef".into(),
    ));
    let public = TokenSpotServer::from_client(TokenSpotClient::with_credentials(String::new(), String::new()));
    let mut tools: Vec<Value> = serde_json::to_value(TokenSpotServer::tool_router().list_all())
        .expect("tools serialize")
        .as_array()
        .expect("tools array")
        .clone();
    tools.sort_by_key(|t| t["name"].as_str().unwrap_or_default().to_string());
    let mut prompts: Vec<Value> = serde_json::to_value(TokenSpotServer::prompt_router().list_all())
        .expect("prompts serialize")
        .as_array()
        .expect("prompts array")
        .clone();
    prompts.sort_by_key(|p| p["name"].as_str().unwrap_or_default().to_string());
    let resources = single_tenant_crypto_exchange_mcp_server::mcp_resources::handlers::list_resources(&public)
        .await
        .expect("resources list");
    let templates = single_tenant_crypto_exchange_mcp_server::mcp_resources::handlers::list_resource_templates(&public)
        .await
        .expect("templates list");
    json!({
        "server_info": serde_json::to_value(&authed.get_info().server_info).expect("server_info serializes"),
        "instructions_with_credentials": authed.get_info().instructions,
        "instructions_public": public.get_info().instructions,
        "tools": tools,
        "prompts": prompts,
        "resources": serde_json::to_value(resources).expect("resources serialize"),
        "resource_templates": serde_json::to_value(templates).expect("templates serialize"),
    })
}

#[tokio::test]
async fn identity_surface_matches_the_pinned_snapshot() {
    let actual = serde_json::to_string_pretty(&build_surface().await).expect("pretty prints");
    assert_eq!(
        actual, SNAPSHOT,
        "LLM-visible MCP surface drifted — if intentional, regenerate with \
         `cargo test --test identity_snapshot_tests -- --ignored regenerate_identity_snapshot`, \
         then HAND-REVIEW the fixture diff"
    );
}

/// Fixture generator — never part of the default suite; run explicitly:
/// `cargo test --test identity_snapshot_tests -- --ignored regenerate_identity_snapshot`.
#[tokio::test]
#[ignore = "fixture generator — run explicitly with --ignored"]
async fn regenerate_identity_snapshot() {
    let out = serde_json::to_string_pretty(&build_surface().await).expect("pretty prints");
    std::fs::write(
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/common/identity_snapshot.json"),
        out,
    )
    .expect("fixture writable");
}
