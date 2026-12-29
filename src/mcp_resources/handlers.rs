use rmcp::{ErrorData as McpError, RoleServer, model::*, service::RequestContext};

use crate::client::ClientError;
use crate::exchange::{endpoints, resource_uris, tool_names};
use crate::mcp_tools::TokenSpotServer;
use crate::types::{Asset, Blockchain, Market};
use crate::utils::address_masker::masking_enabled;
use crate::utils::helpers::json_pretty;
use crate::utils::pii_masker::pii_masking_enabled;
use crate::utils::validators::validate_symbol;
use crate::ws::client::WS_KLINE_INTERVALS;

/// Reject resource URIs containing path traversal attempts.
///
/// Checks for literal `..`, `~`, `\`, null bytes, and double protocol injection.
/// Also decodes percent-encoded sequences (e.g., `%2e%2e%2f` → `../`) before
/// validation to prevent bypass via URL encoding.
pub fn reject_path_traversal(uri: &str) -> Result<(), McpError> {
    let decoded = percent_decode(uri);
    if decoded.contains("..")
        || decoded.contains('~')
        || decoded.contains('\\')
        || decoded.contains('\0')
        || decoded.matches("://").count() > 1
    {
        return Err(McpError::invalid_params(
            format!("Resource URI contains suspicious path patterns: {uri}"),
            None,
        ));
    }
    Ok(())
}

fn percent_decode(s: &str) -> String {
    // Byte-indexed rewrite: the previous iterator-based version
    // consumed the two bytes after '%' even when they did not form a valid
    // escape, then pushed only '%' — silently dropping input bytes ("%zz"
    // decoded to "%", "%2" to "%"). Malformed escapes now re-emit every
    // inspected byte verbatim; decoding can only remove a valid 3-byte
    // escape, never synthesize or drop content. Byte-level semantics
    // (including `as char` for non-ASCII bytes) are unchanged from the
    // original — the result is only used for traversal-pattern checking.
    let bytes = s.as_bytes();
    let mut result = String::with_capacity(s.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if let (Some(h), Some(l)) = (
                bytes.get(i + 1).and_then(|b| hex_val(*b)),
                bytes.get(i + 2).and_then(|b| hex_val(*b)),
            ) && let Some(c) = char::from_u32(u32::from(h << 4 | l))
            {
                result.push(c);
                i += 3;
                continue;
            }
            // Malformed escape (lone '%', truncation, invalid hex):
            // re-emit '%' plus the bytes examined after it.
            let end = (i + 3).min(bytes.len());
            for &b in &bytes[i..end] {
                result.push(b as char);
            }
            i = end;
        } else {
            result.push(bytes[i] as char);
            i += 1;
        }
    }
    result
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// List registered MCP resources.
pub async fn list_resources(_server: &TokenSpotServer) -> Result<ListResourcesResult, McpError> {
    Ok(ListResourcesResult {
        resources: vec![
            Resource::new(resource_uris::SYSTEM_STATUS, "Server Status".to_string())
                .with_description("Current server version, authentication status, and address masking configuration")
                .with_mime_type("application/json"),
            Resource::new(resource_uris::MARKET_SPOT_LIST, "Spot Market List".to_string())
                .with_description(
                    "All trading pairs available on TokenSpot spot market with fee and minimum trade information",
                )
                .with_mime_type("application/json"),
            Resource::new(resource_uris::CURRENCIES, "Supported Currencies".to_string())
                .with_description(
                    "All supported currencies and crypto assets with deposit/withdrawal chain information",
                )
                .with_mime_type("application/json"),
            Resource::new(resource_uris::BLOCKCHAINS, "Supported Blockchains".to_string())
                .with_description(
                    "Supported blockchain networks with explorer URLs, confirmation requirements, and hold timeouts",
                )
                .with_mime_type("application/json"),
            Resource::new(resource_uris::TRADES_RECENT, "Recent Trades (WebSocket)")
                .with_description("Recent trades across all markets from the WebSocket feed")
                .with_mime_type("application/json"),
        ],
        meta: None,
        next_cursor: None,
        // rmcp 3.x (SEP-2549 cache hints): leave SDK defaults — no caching advertised,
        // preserving pre-migration behavior.
        ..Default::default()
    })
}

/// Read a named MCP resource. Delegates to per-resource handler functions.
pub async fn read_resource(
    server: &TokenSpotServer,
    ReadResourceRequestParams { uri, .. }: ReadResourceRequestParams,
    _ctx: RequestContext<RoleServer>,
) -> Result<ReadResourceResponse, McpError> {
    reject_path_traversal(&uri)?;

    match uri.as_str() {
        resource_uris::SYSTEM_STATUS => read_system_status(server, uri).await,
        resource_uris::MARKET_SPOT_LIST => read_market_list(server, uri).await,
        resource_uris::CURRENCIES => read_currencies(server, uri).await,
        resource_uris::BLOCKCHAINS => read_blockchains(server, uri).await,
        resource_uris::TRADES_RECENT => read_recent_trades(server, uri).await,
        // Template resources: `strip_prefix` is both the test and the binding,
        // so there are no unreachable fallback arms (the previous `ok_or_else`
        // after a same-literal `starts_with` guard could never fire).
        _ => {
            if let Some(symbol) = uri.as_str().strip_prefix(resource_uris::MARKET_PREFIX) {
                read_market_ticker(server, uri.clone(), symbol).await
            } else if let Some(id) = uri.as_str().strip_prefix(resource_uris::ASSET_PREFIX) {
                read_asset_detail(server, uri.clone(), id).await
            } else if let Some(symbol) = uri.as_str().strip_prefix(resource_uris::ORDERBOOK_PREFIX) {
                read_orderbook(server, uri.clone(), symbol).await
            } else if let Some(path) = uri.as_str().strip_prefix(resource_uris::KLINE_PREFIX) {
                read_kline(server, uri.clone(), path).await
            } else {
                Err(McpError::resource_not_found(
                    format!("Unknown resource: {uri}"),
                    Some(serde_json::json!({"uri": uri.clone()})),
                ))
            }
        }
    }
    // rmcp 3.x: `resources/read` returns the MRTR-capable `ReadResourceResponse`
    // (Complete | InputRequired). We never require client input, so lift the plain
    // per-resource results via the SDK's `From<ReadResourceResult>` impl.
    .map(Into::into)
}

/// Build the single text-content payload every JSON resource serves:
/// pretty-printed JSON carrying the MIME type the list descriptors
/// advertise. `ResourceContents::text` alone defaults to `text/plain`,
/// which disagreed with the `application/json` declared in
/// `list_resources` .
fn json_contents<T: serde::Serialize>(value: &T, uri: String) -> Result<ResourceContents, McpError> {
    Ok(ResourceContents::text(json_pretty(value)?, uri).with_mime_type("application/json"))
}

// ── Per-resource handler functions ──────────────────────────────────

pub async fn read_system_status(server: &TokenSpotServer, uri: String) -> Result<ReadResourceResult, McpError> {
    let status = serde_json::json!({
        "server": "TokenSpot API-compatible Crypto Exchange MCP Server",
        "version": env!("CARGO_PKG_VERSION"),
        "authenticated": server.client.has_credentials(),
        "address_masking": masking_enabled(),
        "code_masking": crate::utils::address_masker::codes_masking_enabled(),
        "pii_masking": pii_masking_enabled(),
    });
    Ok(ReadResourceResult::new(vec![json_contents(&status, uri)?]))
}

pub async fn read_market_list(server: &TokenSpotServer, uri: String) -> Result<ReadResourceResult, McpError> {
    let markets = server
        .markets_cache
        .get(|| server.client.public_get::<Vec<Market>>(endpoints::MARKETS, &[]))
        .await
        .map_err(McpError::from)?;
    Ok(ReadResourceResult::new(vec![json_contents(&markets, uri)?]))
}

pub async fn read_currencies(server: &TokenSpotServer, uri: String) -> Result<ReadResourceResult, McpError> {
    let assets = server
        .client
        .public_get::<Vec<Asset>>(endpoints::ASSET_LIST, &[])
        .await
        .map_err(McpError::from)?;
    Ok(ReadResourceResult::new(vec![json_contents(&assets, uri)?]))
}

pub async fn read_blockchains(server: &TokenSpotServer, uri: String) -> Result<ReadResourceResult, McpError> {
    let blockchains = server
        .client
        .public_get::<Vec<Blockchain>>(endpoints::ASSET_BLOCKCHAINS, &[])
        .await
        .map_err(McpError::from)?;
    Ok(ReadResourceResult::new(vec![json_contents(&blockchains, uri)?]))
}

pub async fn read_recent_trades(server: &TokenSpotServer, uri: String) -> Result<ReadResourceResult, McpError> {
    let trades = server.ws_state.get_trades_snapshot().await;
    Ok(ReadResourceResult::new(vec![json_contents(&trades, uri)?]))
}

pub async fn read_market_ticker(
    server: &TokenSpotServer,
    uri: String,
    symbol: &str,
) -> Result<ReadResourceResult, McpError> {
    validate_symbol(symbol)?;
    // Phase 1: check WebSocket cache for real-time ticker data
    if let Some(ticker) = server.ws_state.get_ticker(symbol).await {
        return Ok(ReadResourceResult::new(vec![json_contents(&ticker, uri)?]));
    }
    // Phase 2: fall back to REST market list, filter client-side.
    // Docs: GET /markets has no query parameters — ?symbol= is silently ignored.
    let markets = server
        .markets_cache
        .get(|| server.client.public_get::<Vec<Market>>(endpoints::MARKETS, &[]))
        .await
        .map_err(McpError::from)?;
    // `markets` is an Arc<Vec<Market>> from the cache — borrow, don't move.
    let market = markets.iter().find(|m| m.symbol == symbol).ok_or_else(|| {
        McpError::resource_not_found(
            format!("Market not found: {symbol}"),
            Some(serde_json::json!({"symbol": symbol})),
        )
    })?;
    Ok(ReadResourceResult::new(vec![json_contents(market, uri)?]))
}

/// Classify a `/asset/info` lookup failure: genuine not-found
/// stays a resource 404; every other failure (5xx, timeout, auth, parse) is
/// reported as the internal error it actually is. Previously ALL failures
/// masqueraded as "Asset not found", hiding outages behind a 404.
fn asset_lookup_error(id: &str, source: ClientError) -> McpError {
    match source {
        ClientError::Api { ref code, .. } if code.contains("not.found") || code == "HTTP 404" => {
            McpError::resource_not_found(format!("Asset not found: {id}"), Some(serde_json::json!({"id": id})))
        }
        ref e => McpError::internal_error(
            format!("Failed to fetch asset info for '{id}'"),
            Some(serde_json::json!({"id": id, "error": e.to_string()})),
        ),
    }
}

pub async fn read_asset_detail(
    server: &TokenSpotServer,
    uri: String,
    id: &str,
) -> Result<ReadResourceResult, McpError> {
    // Docs: GET /asset/info?id={id} returns a single Asset object (not an array).
    // Previously used /asset/list which has no `id` query parameter — it was silently ignored.
    let asset = server
        .client
        .public_get::<Asset>(endpoints::ASSET_INFO, &[("id".to_string(), id.to_string())])
        .await
        .map_err(|e| asset_lookup_error(id, e))?;
    Ok(ReadResourceResult::new(vec![json_contents(&asset, uri)?]))
}

pub async fn read_orderbook(
    server: &TokenSpotServer,
    uri: String,
    symbol: &str,
) -> Result<ReadResourceResult, McpError> {
    validate_symbol(symbol)?;
    match server.ws_state.get_orderbook(symbol).await {
        Some(ob) => Ok(ReadResourceResult::new(vec![json_contents(&ob, uri)?])),
        None => Err(McpError::resource_not_found(
            "Orderbook not in cache — subscribe to this pair's stream first",
            Some(
                serde_json::json!({"symbol": symbol, "hint": "Use ws_subscribe with the pair name (e.g., \"btcusdt\")"}),
            ),
        )),
    }
}

pub async fn read_kline(server: &TokenSpotServer, uri: String, path: &str) -> Result<ReadResourceResult, McpError> {
    // `split_once` expresses the pair/interval shape directly — no Vec
    // allocation, no manual length check (the miss case IS the error).
    let Some((pair, interval)) = path.split_once('/') else {
        return Err(McpError::invalid_params(
            format!("Invalid kline URI format. Expected: tokenspot://kline/{{pair}}/{{interval}}, got: {uri}"),
            None,
        ));
    };
    let cache_key = format!("{pair}-kline-{interval}");
    match server.ws_state.get_kline(&cache_key).await {
        Some(kline) => Ok(ReadResourceResult::new(vec![json_contents(&kline, uri)?])),
        None => Err(McpError::resource_not_found(
            "Kline not in cache — subscribe to this kline stream first",
            Some(
                serde_json::json!({"cache_key": cache_key, "hint": "Use ws_subscribe with \"{pair}-kline-{interval}\" (e.g., \"btcusdt-kline-1m\")"}),
            ),
        )),
    }
}

/// List registered MCP resource templates.
pub async fn list_resource_templates(_server: &TokenSpotServer) -> Result<ListResourceTemplatesResult, McpError> {
    Ok(ListResourceTemplatesResult::with_all_items(vec![
        ResourceTemplate::new(resource_uris::MARKET_TEMPLATE, "Market Ticker (cached)")
            .with_description("Market ticker data for a specific trading pair symbol (e.g., btcusdt). Uses WebSocket cache when available, falls back to REST API.")
            .with_mime_type("application/json"),
        ResourceTemplate::new(resource_uris::ASSET_TEMPLATE, "Asset Details")
            .with_description("Asset details for a specific asset ID")
            .with_mime_type("application/json"),
        ResourceTemplate::new(resource_uris::ORDERBOOK_TEMPLATE, "Orderbook (cached)")
            .with_description("Orderbook data for a trading pair from the WebSocket cache")
            .with_mime_type("application/json"),
        ResourceTemplate::new(resource_uris::KLINE_TEMPLATE, "Kline Data (cached)")
            .with_description(format!(
                "Kline/candlestick data from the WebSocket cache — the WS interval subset \
                 only ({}); other periods are REST-only ({}). Subscribe \
                 via ws_subscribe with \"{{pair}}-kline-{{interval}}\".",
                WS_KLINE_INTERVALS.join(", "),
                tool_names::GET_KLINE
            ))
            .with_mime_type("application/json"),
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_path_traversal_blocks_dot_dot() {
        assert!(reject_path_traversal("../../etc/passwd").is_err());
    }

    #[test]
    fn reject_path_traversal_blocks_backslash() {
        assert!(reject_path_traversal("path\\to\\secret").is_err());
    }

    #[test]
    fn reject_path_traversal_blocks_null_byte() {
        assert!(reject_path_traversal("path\0secret").is_err());
    }

    #[test]
    fn reject_path_traversal_accepts_valid_uri() {
        assert!(reject_path_traversal("system://status").is_ok());
    }

    // ── malformed escapes re-emit bytes, never drop them ────

    #[test]
    fn percent_decode_lone_percent_preserved() {
        assert_eq!(percent_decode("100%"), "100%");
    }

    #[test]
    fn percent_decode_truncated_escape_reemits_consumed_bytes() {
        assert_eq!(percent_decode("a%2"), "a%2");
        assert_eq!(percent_decode("%A"), "%A");
    }

    #[test]
    fn percent_decode_invalid_hex_reemits_consumed_bytes() {
        assert_eq!(percent_decode("%zz"), "%zz");
        assert_eq!(percent_decode("%G1"), "%G1");
        assert_eq!(percent_decode("x%2z y"), "x%2z y");
    }

    #[test]
    fn percent_decode_valid_escapes_still_decode() {
        assert_eq!(percent_decode("%2e%2e%2f"), "../");
        assert_eq!(percent_decode("a%20b"), "a b");
        // Mixed valid + invalid in one input.
        assert_eq!(percent_decode("%2e%2e%zz"), "..%zz");
    }

    #[tokio::test]
    async fn list_resources_returns_resources() {
        let server = crate::mcp_tools::TokenSpotServer::new();
        let body = list_resources(&server).await.expect("list_resources should succeed");
        assert!(!body.resources.is_empty(), "should list at least one resource");
    }

    // Anti-pattern review finding: the kline template must advertise
    // ONLY the WS interval subset, derived from WS_KLINE_INTERVALS — the old
    // hand-written literal listed all 12 REST periods, steering clients to
    // guaranteed 404s (read_kline reads the WS cache exclusively).
    #[tokio::test]
    async fn kline_template_advertises_only_the_ws_intervals() {
        let server = crate::mcp_tools::TokenSpotServer::new();
        let templates = list_resource_templates(&server)
            .await
            .expect("resource templates must list");
        let body = serde_json::to_string(&templates).expect("templates serialize");
        assert!(body.contains("tokenspot://kline/"), "kline template present: {body}");
        for ws_interval in WS_KLINE_INTERVALS {
            assert!(body.contains(ws_interval), "{ws_interval} must be advertised: {body}");
        }
        for rest_only in ["30m", "2h", "6h", "12h", "3d", "1w"] {
            assert!(
                !body.contains(rest_only),
                "REST-only interval {rest_only} must not be advertised: {body}"
            );
        }
    }

    // ── only genuine not-found maps to a resource 404 ─────

    #[test]
    fn asset_api_not_found_maps_to_resource_not_found() {
        let e = asset_lookup_error(
            "btc",
            ClientError::api("currency.not.found.by.key.and.chain.error", "no such asset"),
        );
        assert!(e.message.contains("not found"), "got: {}", e.message);
    }

    #[test]
    fn asset_http_404_maps_to_resource_not_found() {
        let e = asset_lookup_error("btc", ClientError::api("HTTP 404", "Not Found"));
        assert!(e.message.contains("not found"), "got: {}", e.message);
    }

    #[test]
    fn asset_server_error_is_not_disguised_as_not_found() {
        let e = asset_lookup_error("btc", ClientError::api("HTTP 500", "Internal Server Error"));
        assert!(
            !e.message.to_lowercase().contains("not found"),
            "5xx must not masquerade as 404: {}",
            e.message
        );
        assert!(e.message.contains("Failed to fetch asset info"), "got: {}", e.message);
    }

    #[test]
    fn asset_internal_error_is_not_disguised_as_not_found() {
        let e = asset_lookup_error("btc", ClientError::Internal("connection reset".into()));
        assert!(
            !e.message.to_lowercase().contains("not found"),
            "transport failures must not masquerade as 404: {}",
            e.message
        );
    }
}
