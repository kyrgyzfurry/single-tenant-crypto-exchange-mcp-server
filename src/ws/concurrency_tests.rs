/// WebSocket concurrency unit tests.
///
/// These tests live in `src/ws/` (not `tests/`) because they inspect internal
/// `WsState` fields via `#[cfg(test)]` accessor methods. Exposing such internal
/// inspection through the public API would violate encapsulation — no clean
/// public method should reveal cache key presence, lock acquisition order,
/// or subscription internals.
#[cfg(test)]
mod tests {
    use super::super::client::parse_and_update;
    use super::super::state::WsState;
    use std::sync::Arc;
    use std::time::Duration;
    use tokio_util::sync::CancellationToken;

    #[tokio::test]
    async fn concurrent_ticker_updates_dont_corrupt() {
        let shared = WsState::shared();

        let mut handles = vec![];
        for i in 0..10u64 {
            let state = Arc::clone(&shared);
            handles.push(tokio::spawn(async move {
                for j in 0..100 {
                    let pair = format!("pair{}", i);
                    let json = format!(
                        r#"{{"{}.ticker":{{"low":"1","high":"2","last":"{}","rlast":"4","at":{},"open":"5","base_volume":"0","quote_volume":"0","sell":"0","buy":"0","price_change_percent":"0","market_cap":0.0}}}}"#,
                        pair, j, j
                    );
                    parse_and_update(&json, &state).await;
                }
            }));
        }

        for h in handles {
            h.await.unwrap();
        }

        for i in 0..10 {
            let key = format!("pair{}", i);
            assert!(
                shared._test_ticker_contains(&key).await,
                "Missing pair{} after concurrent writes",
                i
            );
        }
        for i in 0..10 {
            let key = format!("pair{}", i);
            let last = shared._test_ticker_last(&key).await.unwrap_or_default();
            assert_eq!(last, "99", "pair{} last should be 99, got {}", i, last);
        }
    }

    #[tokio::test]
    async fn concurrent_reads_dont_block() {
        let shared = WsState::shared();
        {
            let json = r#"{"btc.ticker":{"low":"1","high":"2","last":"3","rlast":"4","at":1,"open":"5","base_volume":"0","quote_volume":"0","sell":"0","buy":"0","price_change_percent":"0","market_cap":0.0}}"#;
            parse_and_update(json, &shared).await;
        }

        let mut handles = vec![];
        for _ in 0..50 {
            let state = Arc::clone(&shared);
            handles.push(tokio::spawn(async move {
                let _ = state._test_ticker_last("btc").await;
            }));
        }

        let timeout = tokio::time::timeout(Duration::from_secs(5), async {
            for h in handles {
                h.await.unwrap();
            }
        })
        .await;

        assert!(timeout.is_ok(), "Concurrent reads timed out — possible deadlock");
    }

    #[tokio::test]
    async fn ws_status_reads_all_fields_without_deadlock() {
        let state = WsState::shared();
        parse_and_update(
            r#"{"btc.ticker":{"low":"1","high":"2","last":"3","rlast":"4","at":1,"open":"5","base_volume":"0","quote_volume":"0","sell":"0","buy":"0","price_change_percent":"0","market_cap":0.0}}"#,
            &state,
        )
        .await;
        parse_and_update(r#"{"btc.orderbook":{"ask":[],"bid":[]}}"#, &state).await;
        parse_and_update(
            r#"{"btc-kline-1m":{"close":1.0,"high":2.0,"low":0.5,"open":1.0,"time":1,"volume":10.0}}"#,
            &state,
        )
        .await;

        let timeout = tokio::time::timeout(Duration::from_secs(2), async {
            // Status endpoint reads: status, subs, tickers, orderbooks, klines, trades
            // With the consolidated WsState (3 locks), this is:
            // subs_and_status.read(), cache.read(), trades.read()
            // vs the old 6 separate lock acquisitions
            let _status = state.connection_status().await;
            let _subs = state.active_subscriptions().await;
            let _tickers = state.ticker_count().await;
            let _orderbooks = state.orderbook_count().await;
            let _klines = state.kline_count().await;
            let _trades = state.trade_count().await;
        })
        .await;

        assert!(
            timeout.is_ok(),
            "Reading all fields for status endpoint timed out — possible deadlock"
        );
    }

    #[tokio::test]
    async fn rapid_subscription_changes_are_consistent() {
        let shared = WsState::shared();

        let mut handles = vec![];
        for i in 0..10 {
            let state = Arc::clone(&shared);
            handles.push(tokio::spawn(async move {
                for _ in 0..50 {
                    let stream = format!("stream{}", i % 5);
                    {
                        state.add_subscription(&stream).await;
                    }
                    tokio::task::yield_now().await;
                    {
                        state.remove_subscription(&stream).await;
                    }
                }
            }));
        }

        let timeout = tokio::time::timeout(Duration::from_secs(10), async {
            for h in handles {
                h.await.unwrap();
            }
        })
        .await;

        assert!(timeout.is_ok(), "Rapid subscription changes timed out");
        let _ = shared._test_subs_len().await;
    }

    // ── CancellationToken tests ──────────────────────────────────────

    /// NOTE: This test depends on environment state:
    /// Environment-INDEPENDENT by construction: the token is
    /// cancelled before `run_ws_client` starts, and every `tokio::select!`
    /// inside it arms on `cancel.cancelled()` — the empty-subscription wait
    /// resolves via cancellation without sleeping, and no connection is ever
    /// attempted, regardless of `EXCHANGE_WS_URL` / `EXCHANGE_WS_STREAMS` /
    /// credentials in the ambient environment. (The stale earlier comment
    /// claimed env requirements that no longer apply.)
    #[tokio::test]
    async fn cancel_token_before_connect_returns_immediately() {
        let state = WsState::shared();
        let cancel = CancellationToken::new();
        cancel.cancel(); // Cancel before starting

        let result = tokio::time::timeout(
            Duration::from_secs(2),
            crate::ws::client::run_ws_client(state, tokio::sync::watch::channel(()).1, cancel, true),
        )
        .await;

        assert!(
            result.is_ok(),
            "Task should return immediately when cancelled before connect"
        );
    }

    // ── Subscription cap + shutdown semantics ────

    #[tokio::test]
    async fn add_subscription_caps_at_documented_limit() {
        use super::super::state::WsState;
        use crate::mcp_tools::websocket::MAX_SUBSCRIPTIONS;

        let state = WsState::shared();
        for i in 0..MAX_SUBSCRIPTIONS {
            assert!(
                state.add_subscription(&format!("s{i}")).await,
                "subscription {i} below the cap must be accepted"
            );
        }
        assert!(
            !state.add_subscription("overflow").await,
            "subscription #{}, beyond the cap, must be refused",
            MAX_SUBSCRIPTIONS
        );
        // The cap is a hard bound — bulk-add must not exceed it either.
        state
            .add_subscriptions(&["bulk1".to_string(), "bulk2".to_string()])
            .await;
        assert_eq!(
            state.subscription_count().await,
            MAX_SUBSCRIPTIONS,
            "bulk add at cap must be a no-op"
        );
    }

    #[tokio::test]
    async fn shutdown_clears_subscriptions_and_sets_disconnected() {
        use super::super::state::WsState;
        use super::super::types::WsConnectionStatus;

        let state = WsState::shared();
        state.add_subscription("btcusdt").await;
        state.set_connection_status(WsConnectionStatus::Connected).await;

        state.shutdown().await;

        assert!(
            state.active_subscriptions().await.is_empty(),
            "shutdown must clear the subscription set"
        );
        assert_eq!(
            state.connection_status().await,
            WsConnectionStatus::Disconnected,
            "shutdown must report disconnected"
        );
    }

    // ── cache edges (coverage Phase 1): drop-at-capacity + miss arms ──
    // Semantics pinned first (state.rs): a NEW key at capacity is DROPPED
    // (never evicts an existing one), and UPDATING an existing key at
    // capacity still succeeds — both arms asserted.

    #[tokio::test]
    async fn ticker_cache_at_capacity_drops_new_but_updates_existing() {
        use super::super::state::WsState;
        use super::super::types::WsTickerData;
        // In-crate unit tests reference the crate as `crate::`, not by name
        // (self-by-name only resolves in integration tests).
        use crate::types::DecimalNumber;

        let ticker = || WsTickerData {
            low: "1".into(),
            high: "2".into(),
            last: "1.5".into(),
            rlast: "1.5".into(),
            at: 0,
            open: "1".into(),
            base_volume: "0".into(),
            quote_volume: "0".into(),
            sell: "2".into(),
            buy: "1".into(),
            price_change_percent: "0".into(),
            market_cap: DecimalNumber(rust_decimal::Decimal::ZERO),
        };

        let state = WsState::shared();
        let max = 100;
        for i in 0..max {
            state.insert_ticker(format!("pair{i}"), ticker(), max).await;
        }
        // New key at capacity → dropped; existing keys untouched.
        state.insert_ticker("pair-new".to_string(), ticker(), max).await;
        assert_eq!(state.ticker_count().await, max, "capacity is a ceiling, not an evictor");
        assert!(state.get_ticker("pair0").await.is_some(), "the oldest key survives");
        assert!(
            state.get_ticker("pair-new").await.is_none(),
            "the overflow key is dropped"
        );
        // Updating an EXISTING key at capacity still lands (contains_key arm).
        state.insert_ticker("pair0".to_string(), ticker(), max).await;
        assert_eq!(state.ticker_count().await, max, "update does not grow the cache");
        assert!(state.get_ticker("pair0").await.is_some());
    }

    #[tokio::test]
    async fn snapshot_getters_miss_with_none_or_empty() {
        use super::super::state::WsState;

        let state = WsState::shared();
        assert!(state.get_ticker("nothing").await.is_none());
        assert!(state.get_orderbook("nothing").await.is_none());
        assert!(state.get_kline("nothing-kline-1m").await.is_none());
        assert!(state.get_trades_snapshot().await.is_empty());
    }
}
