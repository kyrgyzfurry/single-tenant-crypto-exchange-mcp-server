use rmcp::{ErrorData as McpError, Json, handler::server::wrapper::Parameters, tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::TokenSpotServer;
use crate::exchange::tool_names;
use crate::ws::client::{WS_KLINE_INTERVALS, parse_kline_key, validate_stream_name};

/// Maximum number of concurrent WebSocket stream subscriptions.
pub const MAX_SUBSCRIPTIONS: usize = 50;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StreamListParams {
    /// WebSocket stream names to subscribe/unsubscribe (e.g., "btcusdt", "btcusdt-kline-1m", "ext_markets")
    pub streams: Vec<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct WsStatusResult {
    /// Connection status string
    pub status: String,
    /// Currently active stream subscriptions
    pub subscriptions: Vec<String>,
    /// Consecutive failed WebSocket connect attempts (0 = last attempt succeeded).
    /// Distinguishes "quiet and healthy" from "quiet and dead" now that stdio
    /// mode demotes reconnect chatter to debug.
    pub consecutive_failures: u32,
    /// Cache counts per data type
    pub cache: WsCacheCounts,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct WsCacheCounts {
    pub tickers: usize,
    pub orderbooks: usize,
    pub klines: usize,
    pub trades: usize,
    /// Count of WS messages that failed deserialization (schema mismatches).
    /// Useful for diagnosing cache-stay-empty issues.
    pub dropped_messages: u64,
    /// Unix-millis timestamp of the most recent dropped message,
    /// or `null` if nothing was ever dropped.
    /// Pairs with `dropped_messages` to distinguish "stale failures" from
    /// an ongoing schema mismatch.
    pub last_dropped_at_ms: Option<u64>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct WsSubscriptionResult {
    /// Human-readable message
    pub message: String,
    /// Streams that were *actually* added or removed (a no-op unsubscribe reports none)
    pub streams_affected: Vec<String>,
    /// All currently active subscriptions
    pub all_subscriptions: Vec<String>,
}

#[tool_router(router = websocket_router, vis = "pub")]
impl TokenSpotServer {
    #[tool(
        name = "tokenspot_ws_status",
        description = "Get WebSocket connection status and active stream subscriptions.

Shows current connection state, subscribed streams, the consecutive-connect-failure streak, and cached data counts.
Use this to check if the real-time data feed is active.

Example: Check connection state and cache counts before reading cached market resources.",
        annotations(
            title = "WebSocket Status",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    pub async fn tokenspot_ws_status(&self) -> Result<Json<WsStatusResult>, McpError> {
        let status = self.ws_state.connection_status().await;
        let status_str = status.to_string();
        let subscriptions = self.ws_state.active_subscriptions().await;
        let consecutive_failures = self.ws_state.consecutive_failures();
        let ticker_count = self.ws_state.ticker_count().await;
        let orderbook_count = self.ws_state.orderbook_count().await;
        let kline_count = self.ws_state.kline_count().await;
        let trade_count = self.ws_state.trade_count().await;

        Ok(Json(WsStatusResult {
            status: status_str,
            subscriptions,
            consecutive_failures,
            cache: WsCacheCounts {
                tickers: ticker_count,
                orderbooks: orderbook_count,
                klines: kline_count,
                trades: trade_count,
                dropped_messages: self.ws_state.dropped_count(),
                last_dropped_at_ms: self.ws_state.last_dropped_at_ms(),
            },
        }))
    }

    #[tool(
        name = "tokenspot_ws_subscribe",
        description = "Subscribe to WebSocket streams for real-time data.

Adds streams to the active subscription set. The WebSocket client will reconnect with the updated streams.
Common streams: 'ext_markets' (all trades), '{pair}' for ticker+orderbook (e.g., 'btcusdt'), '{pair}-kline-{interval}' for klines — valid WS intervals: 1m, 5m, 15m, 1h, 4h, 1d only (e.g., 'btcusdt-kline-1m'; use tokenspot_get_kline for other periods).
NOTE: Triggers a WebSocket reconnection.

Example: Subscribe to BTC/USDT ticker + 1m klines: streams=['btcusdt', 'btcusdt-kline-1m']",
        annotations(
            title = "WebSocket Subscribe",
            read_only_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    pub async fn tokenspot_ws_subscribe(
        &self,
        Parameters(params): Parameters<StreamListParams>,
    ) -> Result<Json<WsSubscriptionResult>, McpError> {
        if params.streams.is_empty() {
            return Err(McpError::invalid_params("At least one stream must be specified", None));
        }

        // Validate all stream names first
        for stream in &params.streams {
            if !validate_stream_name(stream) {
                return Err(McpError::invalid_params(
                    format!(
                        "Invalid stream name: '{stream}'. Allowed characters: a-z, A-Z, 0-9, underscore, hyphen, dot."
                    ),
                    None,
                ));
            }
            // Kline streams: only 6 intervals are documented for WS; others
            // would connect but never deliver data (the WS server never
            // errors on bad params). Point exotic intervals
            // at the REST tool, which supports all 12 periods.
            if let Some((_, interval)) = parse_kline_key(stream)
                && !WS_KLINE_INTERVALS.contains(&interval)
            {
                return Err(McpError::invalid_params(
                    format!(
                        "WS kline streams support only intervals {:?}; got '{interval}'. \
                         Use {} (REST) for other periods.",
                        WS_KLINE_INTERVALS,
                        tool_names::GET_KLINE
                    ),
                    None,
                ));
            }
        }

        // Check subscription limit
        let current_count = self.ws_state.active_subscriptions().await.len();
        if current_count + params.streams.len() > MAX_SUBSCRIPTIONS {
            return Err(McpError::invalid_params(
                format!(
                    "Maximum subscriptions ({MAX_SUBSCRIPTIONS}) exceeded. Currently {current_count} active, trying to add {}.",
                    params.streams.len()
                ),
                None,
            ));
        }

        let streams_affected = params.streams.clone();
        let message = if streams_affected.len() == 1 {
            format!("Subscribed to stream: {}", streams_affected[0])
        } else {
            format!("Subscribed to {} streams", streams_affected.len())
        };

        self.ws_state.add_subscriptions(&params.streams).await;
        let all_subscriptions = self.ws_state.active_subscriptions().await;

        Ok(Json(WsSubscriptionResult {
            message,
            streams_affected,
            all_subscriptions,
        }))
    }

    #[tool(
        name = "tokenspot_ws_unsubscribe",
        description = "Unsubscribe from WebSocket streams.

Removes streams from the active subscription set. The WebSocket client will reconnect without these streams.
NOTE: Triggers a WebSocket reconnection.

Example: Stop a kline feed: streams=['btcusdt-kline-1m']",
        annotations(
            title = "WebSocket Unsubscribe",
            read_only_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    pub async fn tokenspot_ws_unsubscribe(
        &self,
        Parameters(params): Parameters<StreamListParams>,
    ) -> Result<Json<WsSubscriptionResult>, McpError> {
        if params.streams.is_empty() {
            return Err(McpError::invalid_params("At least one stream must be specified", None));
        }

        // Honest reporting (observed live): report only streams that were
        // actually subscribed — claiming a non-subscribed stream in
        // streams_affected was an implied-action lie.
        let before = self.ws_state.active_subscriptions().await;
        let streams_affected: Vec<String> = params.streams.iter().filter(|s| before.contains(s)).cloned().collect();
        let message = match streams_affected.len() {
            0 => "No subscriptions changed: none of the requested streams were active".to_string(),
            1 => format!("Unsubscribed from stream: {}", streams_affected[0]),
            n => format!("Unsubscribed from {n} streams"),
        };

        for stream in &params.streams {
            self.ws_state.remove_subscription(stream).await;
        }
        let all_subscriptions = self.ws_state.active_subscriptions().await;

        Ok(Json(WsSubscriptionResult {
            message,
            streams_affected,
            all_subscriptions,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ws::state::WsState;
    use std::sync::Arc;

    fn make_server() -> TokenSpotServer {
        TokenSpotServer {
            ws_state: Arc::new(WsState::new()),
            ..TokenSpotServer::new()
        }
    }

    #[tokio::test]
    async fn ws_status_returns_disconnected_with_empty_cache() {
        let server = make_server();
        let result = server.tokenspot_ws_status().await.unwrap();
        let status = result.0;
        assert_eq!(status.status, "disconnected");
        assert!(status.subscriptions.is_empty());
        assert_eq!(status.cache.tickers, 0);
        assert_eq!(status.cache.orderbooks, 0);
        assert_eq!(status.cache.klines, 0);
        assert_eq!(status.cache.trades, 0);
        assert_eq!(status.cache.dropped_messages, 0);
        assert_eq!(status.cache.last_dropped_at_ms, None);
        assert_eq!(status.consecutive_failures, 0, "fresh state reports no failure streak");
    }

    #[tokio::test]
    async fn ws_status_reports_connect_failure_streak() {
        // Three consecutive connect failures must surface in the status —
        // the operator's in-band view of what the escalation warn reports
        // on stderr (which stdio mode otherwise keeps demoted).
        let server = make_server();
        server.ws_state.set_consecutive_failures(3);
        let status = server.tokenspot_ws_status().await.unwrap().0;
        assert_eq!(status.consecutive_failures, 3);
        // And the streak clears the way the run loop does: on any success.
        server.ws_state.set_consecutive_failures(0);
        let status = server.tokenspot_ws_status().await.unwrap().0;
        assert_eq!(status.consecutive_failures, 0);
    }

    #[tokio::test]
    async fn ws_status_reports_drop_diagnostics_with_timestamp() {
        // Two drops must surface both the count and a
        // plausible unix-ms timestamp.
        let server = make_server();
        server.ws_state.increment_dropped();
        server.ws_state.increment_dropped();
        let status = server.tokenspot_ws_status().await.unwrap().0;
        assert_eq!(status.cache.dropped_messages, 2);
        let ts = status
            .cache
            .last_dropped_at_ms
            .expect("timestamp must be set after drops");
        // Sanity: any real "now" in unix-ms is > 1.7e12 (post-November-2023).
        assert!(ts > 1_700_000_000_000, "implausible unix-ms timestamp: {ts}");
    }

    #[tokio::test]
    async fn subscribe_rejects_empty_stream_list() {
        let server = make_server();
        let params = Parameters(StreamListParams { streams: vec![] });
        let result = server.tokenspot_ws_subscribe(params).await;
        assert!(result.is_err(), "Empty stream list should be rejected");
    }

    #[tokio::test]
    async fn subscribe_rejects_invalid_stream_name() {
        let server = make_server();
        let params = Parameters(StreamListParams {
            streams: vec!["bad stream!".to_string()],
        });
        let result = server.tokenspot_ws_subscribe(params).await;
        assert!(result.is_err(), "Invalid stream name should be rejected");
    }

    #[tokio::test]
    async fn subscribe_accepts_valid_stream() {
        let server = make_server();
        let params = Parameters(StreamListParams {
            streams: vec!["btcusdt".to_string()],
        });
        let result = server.tokenspot_ws_subscribe(params).await;
        assert!(result.is_ok(), "Subscribe should succeed");
    }

    #[tokio::test]
    async fn subscribe_accepts_documented_kline_interval() {
        // The 6 documented WS intervals are accepted.
        let server = make_server();
        for stream in [
            "btcusdt-kline-1m",
            "btcusdt-kline-5m",
            "btcusdt-kline-1h",
            "btcusdt-kline-1d",
        ] {
            let params = Parameters(StreamListParams {
                streams: vec![stream.to_string()],
            });
            let result = server.tokenspot_ws_subscribe(params).await;
            assert!(result.is_ok(), "documented interval '{stream}' should be accepted");
        }
    }

    #[tokio::test]
    async fn subscribe_rejects_undocumented_kline_interval() {
        // Undocumented intervals would silently never deliver
        // data (server never errors) — reject up front, point at REST kline.
        let server = make_server();
        let params = Parameters(StreamListParams {
            streams: vec!["btcusdt-kline-2h".to_string()],
        });
        let err = server
            .tokenspot_ws_subscribe(params)
            .await
            .err()
            .expect("undocumented interval must be rejected");
        assert!(
            err.message.contains("tokenspot_get_kline"),
            "error should point at the REST tool, got: {}",
            err.message
        );
    }

    #[tokio::test]
    async fn subscribe_enforces_max_subscriptions_limit() {
        let server = make_server();
        // Fill up to MAX_SUBSCRIPTIONS
        let streams: Vec<String> = (0..MAX_SUBSCRIPTIONS).map(|i| format!("pair{}", i)).collect();
        let fill_params = Parameters(StreamListParams {
            streams: streams.clone(),
        });
        let result = server.tokenspot_ws_subscribe(fill_params).await;
        assert!(result.is_ok(), "Fill should succeed");

        // Try to add one more
        let params = Parameters(StreamListParams {
            streams: vec!["overflow".to_string()],
        });
        let result = server.tokenspot_ws_subscribe(params).await;
        assert!(result.is_err(), "Should reject over-limit subscribe");
    }

    #[tokio::test]
    async fn unsubscribe_removes_streams() {
        let server = make_server();
        // Subscribe first
        let params = Parameters(StreamListParams {
            streams: vec!["btcusdt".to_string(), "ethusdt".to_string()],
        });
        server.tokenspot_ws_subscribe(params).await.unwrap();

        // Unsubscribe one
        let params = Parameters(StreamListParams {
            streams: vec!["btcusdt".to_string()],
        });
        let result = server.tokenspot_ws_unsubscribe(params).await;
        assert!(result.is_ok(), "Unsubscribe should succeed");
    }

    #[tokio::test]
    async fn unsubscribe_noop_reports_zero_streams_affected() {
        // requesting a non-subscribed stream must not claim it.
        let server = make_server();
        let params = Parameters(StreamListParams {
            streams: vec!["btcusdt".to_string()],
        });
        server.tokenspot_ws_subscribe(params).await.unwrap();

        let params = Parameters(StreamListParams {
            streams: vec!["ethusdt".to_string()],
        });
        let result = server.tokenspot_ws_unsubscribe(params).await.unwrap();
        assert!(
            result.0.streams_affected.is_empty(),
            "nothing was removed, nothing may be claimed: {:?}",
            result.0.streams_affected
        );
        assert!(result.0.message.contains("No subscriptions changed"));
        assert_eq!(result.0.all_subscriptions, vec!["btcusdt".to_string()]);
    }

    #[tokio::test]
    async fn unsubscribe_reports_only_actually_removed_streams() {
        // Mixed request: one subscribed, one not — only the real removal counts.
        let server = make_server();
        let params = Parameters(StreamListParams {
            streams: vec!["btcusdt".to_string(), "ethusdt".to_string()],
        });
        server.tokenspot_ws_subscribe(params).await.unwrap();

        let params = Parameters(StreamListParams {
            streams: vec!["btcusdt".to_string(), "ltcusdt".to_string()],
        });
        let result = server.tokenspot_ws_unsubscribe(params).await.unwrap();
        assert_eq!(result.0.streams_affected, vec!["btcusdt".to_string()]);
        assert_eq!(result.0.all_subscriptions, vec!["ethusdt".to_string()]);
    }

    #[tokio::test]
    async fn unsubscribe_rejects_empty_stream_list() {
        let server = make_server();
        let params = Parameters(StreamListParams { streams: vec![] });
        let result = server.tokenspot_ws_unsubscribe(params).await;
        assert!(result.is_err(), "Empty unsubscribe list should be rejected");
    }
}
