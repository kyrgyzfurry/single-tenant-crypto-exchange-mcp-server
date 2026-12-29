#[macro_use]
pub mod macros;
pub mod account;
pub mod codes;
pub mod deposits;
pub mod params;
pub mod public;
pub mod trading;
pub mod websocket;
pub mod withdrawals;

use std::sync::Arc;

use rmcp::{
    ErrorData as McpError, RoleServer, ServerHandler,
    handler::server::router::{prompt::PromptRouter, tool::ToolRouter},
    model::*,
    prompt_handler,
    service::RequestContext,
    tool_handler,
};

use crate::client::{ClientError, TokenSpotClient};
use crate::exchange::{endpoints, resource_uris};
use crate::types::Market;
use crate::ws::state::{SharedWsState, WsState};

/// The central MCP server instance.
///
/// Responsibilities (delegated to sub-modules):
/// - Tool routing: src/mcp_tools/{public,account,trading,deposits,withdrawals,codes,websocket}.rs
/// - Prompt routing: src/mcp_prompts/handlers.rs
/// - Resource access: src/mcp_resources/handlers.rs
/// - Completions: `complete()` method below
/// - WebSocket state: src/ws/state.rs
///
/// This struct is intentionally thin — all domain logic lives in the delegating modules.
#[derive(Clone)]
pub struct TokenSpotServer {
    pub(crate) client: TokenSpotClient,
    /// Required by the `#[prompt_router]` macro — registered prompts reference this field.
    /// The field is never read directly but the macro uses its type for routing.
    #[expect(dead_code, reason = "macro-required field; never read directly")]
    pub(crate) prompt_router: PromptRouter<Self>,
    pub(crate) ws_state: SharedWsState,
    /// Short-TTL cache for the public `/markets` list, shared by completions
    /// and resources.
    pub(crate) markets_cache: MarketsCache,
}

impl Default for TokenSpotServer {
    fn default() -> Self {
        Self::new()
    }
}

impl TokenSpotServer {
    #[must_use]
    pub fn new() -> Self {
        Self {
            client: TokenSpotClient::new(),
            prompt_router: Self::prompt_router(),
            ws_state: WsState::shared(),
            markets_cache: MarketsCache::new(),
        }
    }

    /// Create server with an externally-constructed client (for testing / DI).
    //
    // Retained for future dependency-injection and test scenarios. Not called
    // by the current transport bootstrap, but provides a public constructor
    // that accepts a pre-built client — useful for integration tests that need
    // to inject mock credentials without touching environment variables.
    /// (Pub-exported: `dead_code` doesn't fire for public API items.)
    #[must_use]
    pub fn from_client(client: TokenSpotClient) -> Self {
        Self {
            client,
            prompt_router: Self::prompt_router(),
            ws_state: WsState::shared(),
            markets_cache: MarketsCache::new(),
        }
    }

    /// Create server with externally-constructed client and WS state.
    /// Used when multiple server instances must share a single WebSocket cache (e.g., HTTP transport).
    #[must_use]
    pub fn from_components(client: TokenSpotClient, ws_state: SharedWsState) -> Self {
        Self {
            client,
            prompt_router: Self::prompt_router(),
            ws_state,
            markets_cache: MarketsCache::new(),
        }
    }

    /// Get a reference to the shared WS cache state.
    pub fn ws_state(&self) -> &SharedWsState {
        &self.ws_state
    }

    /// Combines all domain-specific tool routers into a single unified router.
    pub fn tool_router() -> ToolRouter<Self> {
        Self::public_router()
            + Self::account_router()
            + Self::trading_router()
            + Self::codes_router()
            + Self::deposits_router()
            + Self::withdrawals_router()
            + Self::websocket_router()
    }

    // ========== Completion helpers ==========

    /// Cached public market list — one HTTP round-trip per TTL
    /// window instead of one per keystroke / resource read / prompt embed
    /// (the `trading_analysis` embed reuses this cache: pair metadata is
    /// low-frequency).
    pub(crate) async fn markets(&self) -> Result<Arc<Vec<Market>>, McpError> {
        self.markets_cache
            .get(|| self.client.public_get::<Vec<Market>>(endpoints::MARKETS, &[]))
            .await
            .map_err(McpError::from)
    }

    /// Autocomplete trading-pair symbols from the markets API.
    async fn complete_symbol(&self, prefix: &str) -> Result<CompleteResult, McpError> {
        let markets = self.markets().await?;
        build_completion(filter_symbols(&markets, prefix))
    }

    /// Autocomplete kline period values (minutes).
    fn complete_kline_period(&self, prefix: &str) -> Result<CompleteResult, McpError> {
        const PERIODS: [&str; 12] = [
            "1", "5", "15", "30", "60", "120", "240", "360", "720", "1440", "4320", "10080",
        ];
        let values: Vec<String> = PERIODS
            .iter()
            .filter(|p| p.starts_with(prefix))
            .map(|p| (*p).to_string())
            .collect();
        build_completion(values)
    }

    /// Autocomplete currency codes extracted from market data.
    /// Fetch and filter currency codes for autocomplete.
    async fn complete_currency(&self, prefix: &str) -> Result<CompleteResult, McpError> {
        let currencies = self.fetch_currencies(prefix).await?;
        build_completion(currencies)
    }

    /// Fetch markets and extract matching currency codes.
    async fn fetch_currencies(&self, prefix: &str) -> Result<Vec<String>, McpError> {
        let markets = self.markets().await?;
        Ok(filter_currencies(&markets, prefix))
    }
}

/// Short-TTL cache for the public `/markets` list: completions
/// and resource reads previously triggered a live HTTP round-trip each.
/// `get` takes the fetch operation as a closure so tests can inject a
/// deterministic source and assert fetch counts.
#[derive(Clone)]
pub(crate) struct MarketsCache {
    inner: Arc<MarketsCacheInner>,
}

struct MarketsCacheInner {
    state: tokio::sync::RwLock<Option<(std::time::Instant, Arc<Vec<Market>>)>>,
    ttl: std::time::Duration,
}

impl MarketsCache {
    pub(crate) fn new() -> Self {
        Self {
            inner: Arc::new(MarketsCacheInner {
                state: tokio::sync::RwLock::new(None),
                ttl: std::time::Duration::from_secs(60),
            }),
        }
    }

    #[cfg(test)]
    pub(crate) fn with_ttl(ttl: std::time::Duration) -> Self {
        Self {
            inner: Arc::new(MarketsCacheInner {
                state: tokio::sync::RwLock::new(None),
                ttl,
            }),
        }
    }

    /// Return the market list, fetching it via `fetch` when absent or expired.
    /// Double-checked locking: concurrent callers do not serialize behind the
    /// write lock once a fresh value exists.
    pub(crate) async fn get<F, Fut>(&self, fetch: F) -> Result<Arc<Vec<Market>>, ClientError>
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = Result<Vec<Market>, ClientError>>,
    {
        if let Some((at, markets)) = self.inner.state.read().await.as_ref()
            && at.elapsed() < self.inner.ttl
        {
            return Ok(Arc::clone(markets));
        }
        let mut guard = self.inner.state.write().await;
        if let Some((at, markets)) = guard.as_ref()
            && at.elapsed() < self.inner.ttl
        {
            return Ok(Arc::clone(markets));
        }
        // Propagate the raw ClientError: callers map it via `From<ClientError>`
        // so the structured type/code categorization and warn-level tracing
        // survive the cache boundary (previously flattened to a data-less
        // internal_error here, losing both).
        let markets = Arc::new(fetch().await?);
        *guard = Some((std::time::Instant::now(), Arc::clone(&markets)));
        Ok(markets)
    }
}

impl Default for MarketsCache {
    fn default() -> Self {
        Self::new()
    }
}

/// Case-insensitive prefix filter over market symbols. Case sensitivity
/// previously made "BTC…"-style prefixes match nothing;
/// truncation to the spec cap happens in [`build_completion`].
fn filter_symbols(markets: &[Market], prefix: &str) -> Vec<String> {
    let prefix_lower = prefix.to_lowercase();
    markets
        .iter()
        .filter(|m| m.symbol.to_lowercase().starts_with(&prefix_lower))
        .map(|m| m.symbol.clone())
        .collect()
}

/// Build a spec-honest completion result: records the true
/// `total`, truncates to the 100-value spec cap, and flags `hasMore` when
/// candidates were dropped. `CompletionInfo::with_all_values` hard-codes
/// `hasMore=false`, which misrepresented truncated result sets — clients
/// stopped prefetching even though more options existed.
fn build_completion(values: Vec<String>) -> Result<CompleteResult, McpError> {
    let total = values.len() as u32;
    let has_more = values.len() > CompletionInfo::MAX_VALUES;
    let page: Vec<String> = values.into_iter().take(CompletionInfo::MAX_VALUES).collect();
    let completion =
        CompletionInfo::with_pagination(page, Some(total), has_more).map_err(|e| McpError::internal_error(e, None))?;
    Ok(CompleteResult::new(completion))
}

/// Case-insensitive prefix filter over market units, returning candidates
/// **as-is (lowercase)** — the API convention every tool validator enforces.
/// Upper-casing candidates made autocompleted values fail `validate_currency`
/// on the very next call. Sorted + deduped via `BTreeSet`;
/// truncation to the spec cap happens in [`build_completion`].
fn filter_currencies(markets: &[Market], prefix: &str) -> Vec<String> {
    let prefix_lower = prefix.to_lowercase();
    markets
        .iter()
        .flat_map(|m| [&m.ask_unit, &m.bid_unit])
        .filter(|c| c.to_lowercase().starts_with(&prefix_lower))
        .cloned()
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// Fixed-window rate limiter for `completion/complete` requests — MCP spec
/// Security MUST ("Implement appropriate rate limiting"). Global across
/// connections, because symbol/currency completions each trigger a live HTTP
/// round-trip to the public `/markets` endpoint.
mod completion_rate_limit {
    use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

    /// Max allowed completions per window. Generous for interactive use
    /// (the spec says clients SHOULD debounce) while stopping floods from
    /// amplifying into API calls.
    pub const MAX_PER_WINDOW: u32 = 30;
    /// Window length in seconds.
    pub const WINDOW_SECS: u64 = 60;

    /// Fixed-window limiter: extracted from module statics so
    /// tests run on isolated instances — no `reset()`, no cross-test
    /// coupling, safe to parallelize.
    pub struct CompletionRateLimiter {
        count: AtomicU32,
        window_start: AtomicU64,
    }

    impl CompletionRateLimiter {
        pub const fn new() -> Self {
            Self {
                count: AtomicU32::new(0),
                window_start: AtomicU64::new(0),
            }
        }

        /// Returns `true` when the request is within the limit. `now_secs` is
        /// injectable so tests can advance time deterministically. Relaxed
        /// ordering is deliberate: approximate counting is fine for rate limiting.
        pub fn allow(&self, now_secs: u64) -> bool {
            let start = self.window_start.load(Ordering::Relaxed);
            if start == 0 || now_secs.saturating_sub(start) >= WINDOW_SECS {
                self.window_start.store(now_secs, Ordering::Relaxed);
                self.count.store(1, Ordering::Relaxed);
                return true;
            }
            self.count.fetch_add(1, Ordering::Relaxed) < MAX_PER_WINDOW
        }
    }

    /// Process-wide limiter — global across connections because every
    /// completion can trigger a live `/markets` round-trip.
    static GLOBAL: std::sync::OnceLock<CompletionRateLimiter> = std::sync::OnceLock::new();

    /// Production entry point (unchanged signature at the call site).
    pub fn allow(now_secs: u64) -> bool {
        GLOBAL.get_or_init(CompletionRateLimiter::new).allow(now_secs)
    }
}

// ============================================================
// ServerHandler via #[tool_handler] + #[prompt_handler] macros
// ============================================================

#[tool_handler]
#[prompt_handler]
impl ServerHandler for TokenSpotServer {
    fn get_info(&self) -> ServerConfig {
        let mut info = ServerConfig::default();
        // Advertise OUR identity, not rmcp's: the defaulted `Implementation` is
        // built in the rmcp crate's context, so a live smoke observed
        // "rmcp v3.3.0" on the wire. Name matches the startup banner; the
        // version rides CARGO_PKG_VERSION (bumps itself at release bumps).
        info.server_info = Implementation::new(
            "TokenSpot API-compatible Crypto Exchange MCP Server",
            env!("CARGO_PKG_VERSION"),
        );
        info.instructions = Some(format!(
            "TokenSpot API-compatible Crypto Exchange MCP Server v{} — {}. Data protection: wallet addresses and transaction ids are abbreviated by default (e.g., first4...last3), and identity fields (email, names, client IDs) are masked. Masked values are intentional abbreviations — never guess or reconstruct the hidden characters. Full values require restarting the server with EXCHANGE_MASK_ADDRESSES=false (addresses/txids) or EXCHANGE_MASK_PII=false (identity fields). Code creation is blocked by default (a masked code is irrecoverable) — restart with EXCHANGE_MASK_CODES=false to create codes; codes then return in full while addresses stay masked.",
            env!("CARGO_PKG_VERSION"),
            if self.client.has_credentials() {
                "authenticated (private tools available)"
            } else {
                "public mode (set env vars for private tools)"
            }
        ));
        info.capabilities = ServerCapabilities::builder()
            .enable_tools()
            .enable_resources()
            .enable_prompts()
            .enable_completions()
            .build();
        info
    }

    // ========== MCP COMPLETION ==========

    async fn complete(
        &self,
        request: CompleteRequestParams,
        _ctx: RequestContext<RoleServer>,
    ) -> Result<CompleteResult, McpError> {
        let argument_name = &request.argument.name;
        let prefix = &request.argument.value;

        // P0.5 — MCP spec Security MUSTs: "Validate all completion inputs" and
        // "Implement appropriate rate limiting". Both gates run before any
        // completion work (notably the live /markets round-trips) executes.
        crate::utils::validators::validate_completion_input(prefix, argument_name)?;
        let now_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if !completion_rate_limit::allow(now_secs) {
            // Implementation-defined server-error slot (-32001, below rmcp's
            // spec-reserved -32020..-32022 and distinct from RESOURCE_NOT_FOUND).
            const COMPLETION_RATE_LIMITED: ErrorCode = ErrorCode(-32001);
            return Err(McpError::new(
                COMPLETION_RATE_LIMITED,
                "completion rate limit exceeded — too many completion/complete requests",
                Some(serde_json::json!({
                    "limit": completion_rate_limit::MAX_PER_WINDOW,
                    "window_secs": completion_rate_limit::WINDOW_SECS,
                })),
            ));
        }

        // Handle prompt argument completions
        if let Reference::Prompt(prompt_ref) = &request.r#ref {
            match prompt_ref.name.as_str() {
                "trading_analysis" => match argument_name.as_str() {
                    "symbol" => return self.complete_symbol(prefix).await,
                    "interval" => return self.complete_kline_period(prefix),
                    _ => {}
                },
                // Known prompts with a single completable argument: complete it
                // when the argument matches, otherwise fall through to empty
                // completions below (unknown ARGUMENT on a known prompt is
                // graceful-empty, not an error).
                "deposit_guide" => {
                    if argument_name == "currency" {
                        return self.complete_currency(prefix).await;
                    }
                }
                "place_order_guided" => {
                    if argument_name == "symbol" {
                        return self.complete_symbol(prefix).await;
                    }
                }
                "withdraw_guided" => {
                    if argument_name == "currency" {
                        return self.complete_currency(prefix).await;
                    }
                }
                "cancel_order_guided" => {
                    if argument_name == "symbol" {
                        return self.complete_symbol(prefix).await;
                    }
                }
                // MCP Completion spec (Error Handling): servers SHOULD return
                // standard JSON-RPC errors for common failure cases — unknown
                // prompt name → -32602.
                _ => {
                    return Err(McpError::invalid_params(
                        format!("Unknown prompt name for completion: '{}'", prompt_ref.name),
                        None,
                    ));
                }
            }
        }

        // Handle resource template argument completions
        if let Reference::Resource(resource_ref) = &request.r#ref {
            match resource_ref.uri.as_str() {
                resource_uris::MARKET_TEMPLATE if argument_name == "symbol" => {
                    return self.complete_symbol(prefix).await;
                }
                resource_uris::ASSET_TEMPLATE if argument_name == "id" => {
                    // Asset ID completion — no dedicated lookup API; return empty
                }
                _ => {}
            }
        }

        // Default: return empty completions
        Ok(CompleteResult::default())
    }

    // ========== MCP RESOURCES ==========

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _ctx: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, McpError> {
        crate::mcp_resources::handlers::list_resources(self).await
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        ctx: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, McpError> {
        crate::mcp_resources::handlers::read_resource(self, request, ctx).await
    }

    // ========== MCP RESOURCE TEMPLATES ==========

    async fn list_resource_templates(
        &self,
        _request: Option<PaginatedRequestParams>,
        _ctx: RequestContext<RoleServer>,
    ) -> Result<ListResourceTemplatesResult, McpError> {
        crate::mcp_resources::handlers::list_resource_templates(self).await
    }
}

#[cfg(test)]
mod completion_tests {
    use super::*;

    /// runs on an isolated instance — no global reset, no
    /// cross-test coupling, safe under parallel test execution.
    #[test]
    fn rate_limit_window_behavior() {
        let limiter = completion_rate_limit::CompletionRateLimiter::new();

        // Fill a window at t=1000: all MAX_PER_WINDOW requests allowed.
        for _ in 0..completion_rate_limit::MAX_PER_WINDOW {
            assert!(limiter.allow(1000));
        }
        // Same window: over the limit.
        assert!(!limiter.allow(1000 + 30));

        // Past the window: a fresh one opens (resets the count).
        let next_window = 1000 + completion_rate_limit::WINDOW_SECS + 1;
        assert!(limiter.allow(next_window));
        assert!(limiter.allow(next_window + 5));
    }

    #[test]
    fn completions_capability_is_declared() {
        let caps = TokenSpotServer::new().get_info().capabilities;
        assert!(
            caps.completions.is_some(),
            "MCP spec requires servers supporting completions to declare the completions capability"
        );
    }

    // ── currency candidates must be usable downstream ──────

    fn test_market(sym: &str, ask: &str, bid: &str) -> Market {
        Market {
            symbol: sym.to_string(),
            name: format!("{sym} market"),
            ask_unit: ask.to_string(),
            bid_unit: bid.to_string(),
            min_ask: "0.0001".to_string(),
            min_bid: "0.0001".to_string(),
            maker_fee: "0.1".to_string(),
            taker_fee: "0.2".to_string(),
        }
    }

    #[test]
    fn currency_candidates_stay_lowercase() {
        let markets = vec![
            test_market("btcusdt", "btc", "usdt"),
            test_market("ethusdt", "eth", "usdt"),
            test_market("btckgs", "btc", "kgs"),
        ];
        assert_eq!(
            filter_currencies(&markets, "BT"),
            vec!["btc".to_string()],
            "case-insensitive match, lowercase output"
        );
        assert_eq!(filter_currencies(&markets, "US"), vec!["usdt".to_string()]);
    }

    #[test]
    fn every_currency_candidate_passes_validation() {
        let markets = vec![
            test_market("btcusdt", "btc", "usdt"),
            test_market("ethusd", "eth", "usd"),
        ];
        for candidate in filter_currencies(&markets, "") {
            assert!(
                crate::utils::validate_currency(&candidate).is_ok(),
                "candidate '{candidate}' must be accepted by validate_currency"
            );
        }
    }

    #[test]
    fn currency_candidates_are_deduped() {
        let markets: Vec<Market> = (0..150)
            .map(|i| test_market(&format!("p{i}x"), &format!("cur{i}"), "x"))
            .collect();
        let all = filter_currencies(&markets, "");
        assert_eq!(all.len(), 151, "150 units + shared 'x' base, deduped");
        let unique: std::collections::BTreeSet<&String> = all.iter().collect();
        assert_eq!(all.len(), unique.len(), "no duplicates");
    }

    // ── truncated completions must say so ─────────────────

    #[test]
    fn truncated_completions_report_has_more_and_total() {
        let values: Vec<String> = (0..150).map(|i| format!("v{i}")).collect();
        let result = build_completion(values).expect("build must succeed");
        assert!(
            result.completion.has_more_results(),
            "150 candidates truncated to 100 must set hasMore"
        );
        assert_eq!(result.completion.total_available(), Some(150));
        assert_eq!(
            result.completion.values.len(),
            100,
            "spec caps completions at 100 values"
        );
    }

    // ── : completion match arms must track registered prompts ──
    // (An arm for a renamed/removed prompt would silently stop erroring or
    // start erroring for a valid prompt.)

    #[test]
    fn completion_prompt_names_match_registered_prompts() {
        let router = TokenSpotServer::prompt_router();
        for name in [
            "trading_analysis",
            "deposit_guide",
            "place_order_guided",
            "withdraw_guided",
            "cancel_order_guided",
        ] {
            assert!(
                router.has_route(name),
                "completion match arm '{name}' must correspond to a registered prompt"
            );
        }
        assert!(
            !router.has_route("nonexistent_prompt"),
            "sanity: the unknown-name error path must not shadow a real prompt"
        );
    }

    #[test]
    fn untruncated_completions_report_exact_total() {
        let result = build_completion(vec!["btc".to_string(), "usdt".to_string()]).expect("build must succeed");
        assert!(!result.completion.has_more_results());
        assert_eq!(result.completion.total_available(), Some(2));
        assert_eq!(result.completion.values.len(), 2);

        let empty = build_completion(Vec::new()).expect("empty build must succeed");
        assert!(!empty.completion.has_more_results());
        assert_eq!(empty.completion.total_available(), Some(0));
    }

    // ── case-insensitive symbols + MarketsCache ────────────

    #[test]
    fn symbol_candidates_match_case_insensitively() {
        let markets = vec![
            test_market("btcusdt", "btc", "usdt"),
            test_market("ethusdt", "eth", "usdt"),
        ];
        assert_eq!(
            filter_symbols(&markets, "BTC"),
            vec!["btcusdt".to_string()],
            "uppercase prefix must match lowercase symbols"
        );
        assert_eq!(filter_symbols(&markets, "eth"), vec!["ethusdt".to_string()]);
        assert!(filter_symbols(&markets, "sol").is_empty());
    }

    #[tokio::test]
    async fn markets_cache_fetches_once_within_ttl() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let cache = MarketsCache::with_ttl(std::time::Duration::from_secs(60));
        let fetches = Arc::new(AtomicUsize::new(0));
        let f = Arc::clone(&fetches);
        let first = cache
            .get(move || {
                let f = Arc::clone(&f);
                async move {
                    f.fetch_add(1, Ordering::SeqCst);
                    Ok(vec![test_market("btcusdt", "btc", "usdt")])
                }
            })
            .await
            .expect("first get must fetch");
        assert_eq!(first.len(), 1);
        assert_eq!(fetches.load(Ordering::SeqCst), 1);

        // Second call within the TTL must serve the cached list — its fetch
        // closure counts and would return a DIFFERENT (empty) list if run.
        let refetches = Arc::new(AtomicUsize::new(0));
        let f2 = Arc::clone(&refetches);
        let second = cache
            .get(move || {
                let f2 = Arc::clone(&f2);
                async move {
                    f2.fetch_add(1, Ordering::SeqCst);
                    Ok(Vec::new())
                }
            })
            .await
            .expect("second get must succeed");
        assert_eq!(second.len(), 1, "must return the cached list, not the fresh fetch");
        assert_eq!(refetches.load(Ordering::SeqCst), 0, "no refetch within TTL");
    }

    #[tokio::test]
    async fn markets_cache_refetches_after_ttl_expiry() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        // Zero TTL: every entry is expired the moment it is stored.
        let cache = MarketsCache::with_ttl(std::time::Duration::ZERO);
        let fetches = Arc::new(AtomicUsize::new(0));
        for expected in 1..=2 {
            let f = Arc::clone(&fetches);
            let markets = cache
                .get(move || {
                    let f = Arc::clone(&f);
                    async move {
                        f.fetch_add(1, Ordering::SeqCst);
                        Ok(vec![test_market("btcusdt", "btc", "usdt")])
                    }
                })
                .await
                .expect("get must succeed");
            assert_eq!(markets.len(), 1);
            assert_eq!(fetches.load(Ordering::SeqCst), expected);
        }
    }
}
