use serde::{Deserialize, Serialize};

use crate::types::DecimalNumber;

// ── WS Schema Verification Notes ─────────────────────────
//
// The WebSocket API is now OFFICIALLY documented: api-docs.tokenspot.com
// has a dedicated WS chapter (endpoint `wss://ws.tokenspot.com/?stream=…`).
// Historically that chapter did not exist and the structs below were
// reverse-engineered from live traffic (major spot pairs and
// ext_markets streams). Status after re-verification against the docs:
//
// Struct | Status
// -------------------|---------------------------------------------------
// WsTickerData | ✅ DOCS-CONFIRMED and LIVE-CONFIRMED (a live session
// | on an actively-trading pair: the ticker cache populated
// | within ~2 min of subscribing; the channel is
// | trade-activity-gated — a frozen pair produced 0
// | ticker messages while orderbooks flowed). Shape:
// | price/volume
// | fields are strings, `at` an int, `market_cap` a
// | Float → lenient `DecimalNumber`.
// | Requires an explicit `stream={pair}` subscription.
// WsOrderbookEntry | ✅ VERIFIED live (stripped `id`, `rate_source`,
// | `rate_source_s`, `type` — absent in live data).
// | Note: the official docs DO list those extra
// | fields — a docs-vs-live drift; the stripped
// | struct deserializes both shapes (no
// | `deny_unknown_fields`).
// WsKlineData | ✅ VERIFIED live + docs-confirmed. Kline streams
// | `{pair}-kline-{interval}` support only 6
// | intervals (1m, 5m, 15m, 1h, 4h, 1d) — enforced at
// | subscribe time (`WS_KLINE_INTERVALS`); other
// | periods are REST-only. One message per interval.
// WsTradeEntry | ✅ VERIFIED live + docs-confirmed (ext_markets).
//
// Server behavior (official docs): the WS server NEVER returns errors —
// an invalid pair/interval simply connects but delivers no data. The
// only failure signals are client-side liveness (pong-based reconnect,
// ) and the diagnostic counters (`dropped_messages`,
// `last_dropped_at_ms`).
//
// Original investigation history: a temporary `tokenspot://ws/raw`
// resource exposed the last 50 raw WS messages for shape analysis and
// was removed before commit; trades were verified by manual BTC/USDT
// orders observed through ext_markets.
// ──────────────────────────────────────────────────────────────────────

/// Ticker data from `{pair}.ticker` messages.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WsTickerData {
    pub low: String,
    pub high: String,
    pub last: String,
    pub rlast: String,
    pub at: i64,
    pub open: String,
    pub base_volume: String,
    pub quote_volume: String,
    pub sell: String,
    pub buy: String,
    pub price_change_percent: String,
    pub market_cap: DecimalNumber,
}

/// A single orderbook entry (ask or bid).
/// Fields match live WS data from wss://ws.tokenspot.com:
/// `{"amount":"...", "factor":"...", "price":"...", "volume":"..."}`
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WsOrderbookEntry {
    pub price: String,
    pub volume: String,
    pub amount: String,
    pub factor: String,
}

/// Orderbook data from `{pair}.orderbook` messages.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WsOrderbookData {
    pub ask: Vec<WsOrderbookEntry>,
    pub bid: Vec<WsOrderbookEntry>,
}

/// Kline/candlestick data from `{pair}-kline-{interval}` messages.
/// OHLCV values are exact `DecimalNumber`s: the REST kline
/// endpoint already preserves exact decimals; the WS cache previously
/// round-tripped prices through f64.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WsKlineData {
    pub close: DecimalNumber,
    pub high: DecimalNumber,
    pub low: DecimalNumber,
    pub open: DecimalNumber,
    pub time: i64,
    pub volume: DecimalNumber,
}

/// A single trade entry from `ext_markets.trades` messages.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WsTradeEntry {
    pub tid: i64,
    pub market: String,
    #[serde(rename = "type")]
    pub trade_type: String,
    pub date: i64,
    pub amount: String,
    pub price: String,
    pub volume: String,
    pub ask: String,
    pub bid: String,
}

/// Wrapper for `ext_markets.trades` messages.
#[derive(Debug, Clone, Deserialize)]
pub struct WsTradesData {
    pub trades: Vec<WsTradeEntry>,
}

/// Connection status of the WebSocket client.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WsConnectionStatus {
    Disconnected,
    Connecting,
    Connected,
    Reconnecting,
    Failed(String),
}

impl std::fmt::Display for WsConnectionStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WsConnectionStatus::Disconnected => write!(f, "disconnected"),
            WsConnectionStatus::Connecting => write!(f, "connecting"),
            WsConnectionStatus::Connected => write!(f, "connected"),
            WsConnectionStatus::Reconnecting => write!(f, "reconnecting"),
            WsConnectionStatus::Failed(err) => write!(f, "failed: {err}"),
        }
    }
}

#[cfg(test)]
mod display_tests {
    use super::WsConnectionStatus as S;

    // Every Display arm, including the two the status
    // tool's happy paths never render (Reconnecting, Failed).
    #[test]
    fn connection_status_display_covers_all_variants() {
        assert_eq!(S::Disconnected.to_string(), "disconnected");
        assert_eq!(S::Connecting.to_string(), "connecting");
        assert_eq!(S::Connected.to_string(), "connected");
        assert_eq!(S::Reconnecting.to_string(), "reconnecting");
        assert_eq!(S::Failed("boom".to_string()).to_string(), "failed: boom");
    }
}
