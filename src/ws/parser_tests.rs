/// WebSocket parser unit tests.
///
/// These tests live in `src/ws/` (not `tests/`) because they inspect internal
/// `WsState` fields via `#[cfg(test)]` accessor methods. Exposing such internal
/// inspection through the public API would violate encapsulation — no clean
/// public method should reveal cache key presence or trade counts.
#[cfg(test)]
mod tests {
    use super::super::client::{build_url, parse_and_update};
    use super::super::state::WsState;
    use std::sync::Arc;

    /// Helper: create a fresh shared WsState for testing.
    fn make_state() -> Arc<WsState> {
        WsState::shared()
    }

    // ── build_url normalization + encoding ────────────────

    #[test]
    fn build_url_trims_trailing_slash() {
        let a = build_url("wss://ws.tokenspot.com", &["btcusdt".to_string()]);
        let b = build_url("wss://ws.tokenspot.com/", &["btcusdt".to_string()]);
        assert_eq!(a, b);
        assert_eq!(a, "wss://ws.tokenspot.com/?stream=btcusdt");
    }

    #[test]
    fn build_url_encodes_unsafe_stream_characters() {
        // Defense-in-depth: validate_stream_name should reject these first,
        // but the builder must not interpolate them raw if ever reached.
        assert_eq!(
            build_url("wss://host", &["btc usdt".to_string()]),
            "wss://host/?stream=btc%20usdt"
        );
        assert_eq!(
            build_url("wss://host", &["a&b=c".to_string()]),
            "wss://host/?stream=a%26b%3Dc"
        );
    }

    #[test]
    fn build_url_joins_multiple_streams() {
        let url = build_url("wss://host", &["a".to_string(), "b-kline-1m".to_string()]);
        assert_eq!(url, "wss://host/?stream=a&stream=b-kline-1m");
    }

    #[test]
    fn build_url_preserves_unreserved_characters_verbatim() {
        assert_eq!(
            build_url("wss://host", &["btc_usdt-kline.1m".to_string()]),
            "wss://host/?stream=btc_usdt-kline.1m"
        );
    }

    #[tokio::test]
    async fn parse_ticker_message() {
        let state = make_state();
        let json = r#"{"ethbwp.ticker":{"low":"0.000001","high":"0.000002","last":"0.0000015","rlast":"0.0000015","at":1717000000,"open":"0.000001","base_volume":"1000000","quote_volume":"500","sell":"0.0000015","buy":"0.0000014","price_change_percent":"+50.00","market_cap":0.0}}"#;

        parse_and_update(json, &state).await;

        assert!(
            state._test_ticker_contains("ethbwp").await,
            "Expected 'ethbwp' key in tickers cache"
        );
    }

    #[tokio::test]
    async fn parse_unknown_pair_ticker() {
        let state = make_state();
        let json = r#"{"UNKNOWNPAIR.ticker":{"low":"0.000001","high":"0.000002","last":"0.0000015","rlast":"0.0000015","at":1717000000,"open":"0.000001","base_volume":"1000000","quote_volume":"500","sell":"0.0000015","buy":"0.0000014","price_change_percent":"+50.00","market_cap":0.0}}"#;

        parse_and_update(json, &state).await;

        assert!(state._test_ticker_contains("UNKNOWNPAIR").await);
    }

    #[tokio::test]
    async fn parse_orderbook_message() {
        let state = make_state();
        let json = r#"{"ethbwp.orderbook":{"ask":[{"id":1,"price":"0.0000015","volume":"100","amount":"0.00015","factor":"1","rate_source":"","rate_source_s":"","type":"ask"}],"bid":[{"id":2,"price":"0.0000014","volume":"200","amount":"0.00028","factor":"1","rate_source":"","rate_source_s":"","type":"bid"}]}}"#;

        parse_and_update(json, &state).await;

        assert!(
            state._test_orderbook_contains("ethbwp").await,
            "Expected 'ethbwp' key in orderbooks cache"
        );
    }

    #[tokio::test]
    async fn parse_empty_orderbook() {
        let state = make_state();
        let json = r#"{"empty.orderbook":{"ask":[],"bid":[]}}"#;

        parse_and_update(json, &state).await;

        let ob = state._test_orderbook_get("empty").await.unwrap();
        assert!(ob.ask.is_empty());
        assert!(ob.bid.is_empty());
    }

    #[tokio::test]
    async fn parse_kline_message() {
        let state = make_state();
        let json = r#"{"btcusdt-kline-1m":{"close":63000.0,"high":63100.0,"low":62900.0,"open":62950.0,"time":1717000000,"volume":12.5}}"#;

        parse_and_update(json, &state).await;

        assert!(
            state._test_kline_contains("btcusdt-kline-1m").await,
            "Expected kline key"
        );
    }

    #[tokio::test]
    async fn parse_kline_preserves_decimal_precision() {
        // WS kline values must not round-trip through f64
        // (0.1 would become 0.1000000000000000055511…).
        let state = make_state();
        let json =
            r#"{"btcusdt-kline-1m":{"close":0.1,"high":63000.5,"low":0.1,"open":1.5,"time":1717000000,"volume":12.5}}"#;
        parse_and_update(json, &state).await;
        let k = state.get_kline("btcusdt-kline-1m").await.expect("kline cached");
        assert_eq!(k.close.to_decimal().to_string(), "0.1");
        assert_eq!(k.high.to_decimal().to_string(), "63000.5");
    }

    #[tokio::test]
    async fn parse_kline_with_hyphen_in_pair() {
        // Some pairs like "ethbwp" have no hyphen in the name, but the kline key has "-kline-"
        // This test verifies the parser correctly identifies "{pair}-kline-{interval}" format
        let state = make_state();
        let json =
            r#"{"ethbwp-kline-1m":{"close":1.0,"high":2.0,"low":0.5,"open":1.0,"time":1717000000,"volume":10.0}}"#;
        parse_and_update(json, &state).await;
        assert!(
            state._test_kline_contains("ethbwp-kline-1m").await,
            "Kline key 'ethbwp-kline-1m' should be in cache"
        );
    }

    #[tokio::test]
    async fn parse_trades_message() {
        let state = make_state();
        let json = r#"{"ext_markets.trades":{"trades":[{"tid":1,"market":"btcusd","type":"buy","date":1717000000,"amount":"0.01","price":"63000","volume":"630","ask":"63001","bid":"62999"}]}}"#;

        parse_and_update(json, &state).await;

        assert_eq!(state._test_trades_len().await, 1);
    }

    #[tokio::test]
    async fn parse_multi_key_message() {
        let state = make_state();
        let json = r#"{"pair1.ticker":{"low":"1","high":"2","last":"1.5","rlast":"1.5","at":1,"open":"1","base_volume":"100","quote_volume":"50","sell":"1.5","buy":"1.4","price_change_percent":"50","market_cap":0.0},"pair2.ticker":{"low":"3","high":"4","last":"3.5","rlast":"3.5","at":2,"open":"3","base_volume":"200","quote_volume":"100","sell":"3.5","buy":"3.4","price_change_percent":"16.67","market_cap":0.0}}"#;

        parse_and_update(json, &state).await;

        assert!(state._test_ticker_contains("pair1").await);
        assert!(state._test_ticker_contains("pair2").await);
        assert!(!state._test_orderbook_contains("pair1").await);
    }

    #[tokio::test]
    async fn non_object_input_is_safe() {
        let state = make_state();
        // Array instead of object
        parse_and_update("[1, 2, 3]", &state).await;
        assert!(state._test_cache_is_empty().await);
    }

    #[tokio::test]
    async fn non_json_input_is_safe() {
        let state = make_state();
        parse_and_update("not json at all", &state).await;
        assert!(state._test_cache_is_empty().await);
    }

    #[tokio::test]
    async fn empty_object_is_safe() {
        let state = make_state();
        parse_and_update("{}", &state).await;
        assert!(state._test_cache_is_empty().await);
    }

    #[tokio::test]
    async fn invalid_ticker_data_is_safe() {
        let state = make_state();
        // Missing required fields in ticker
        let json = r#"{"bad.ticker":{"last":"0.000001"}}"#;
        parse_and_update(json, &state).await;
        assert!(!state._test_ticker_contains("bad").await);
    }

    #[tokio::test]
    async fn null_value_is_safe() {
        let state = make_state();
        let json = r#"{"key1":null}"#;
        parse_and_update(json, &state).await;
        assert!(state._test_cache_is_empty().await);
    }

    #[tokio::test]
    async fn oversized_message_is_safe() {
        let state = make_state();
        // Create a message larger than 64KB
        let big_value = "x".repeat(70000);
        let json = format!(r#"{{"key":"{}"}}"#, big_value);
        parse_and_update(&json, &state).await;
        // No panic, no data written
        assert!(state._test_cache_is_empty().await);
    }

    #[tokio::test]
    async fn excessive_keys_message_is_safe() {
        let state = make_state();
        // Create a message with >100 keys
        let mut parts = Vec::new();
        for i in 0..101 {
            parts.push(format!(r#""key{}":null"#, i));
        }
        let json = format!("{{{}}}", parts.join(","));
        parse_and_update(&json, &state).await;
        // No panic, no data written
        assert!(state._test_cache_is_empty().await);
    }

    #[tokio::test]
    async fn trades_ring_buffer_behavior() {
        let state = make_state();

        // Fill with 150 trades (buffer max is 100)
        for i in 0..150u64 {
            let json = format!(
                r#"{{"ext_markets.trades":{{"trades":[{{"tid":{},"market":"btcusd","type":"buy","date":{},"amount":"0.01","price":"63000","volume":"630","ask":"63001","bid":"62999"}}]}}}}"#,
                i,
                1717000000 + i
            );
            parse_and_update(&json, &state).await;
        }

        let trades = state.get_trades_snapshot().await;
        // Should have at most 100 trades
        assert!(trades.len() <= 100, "Expected ≤100 trades, got {}", trades.len());
        // The oldest entries (tid 0-49) should be evicted
        assert!(trades.last().unwrap().tid >= 50);
    }
}
