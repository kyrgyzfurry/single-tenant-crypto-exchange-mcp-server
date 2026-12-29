use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::{RwLock, watch};

use super::types::{WsConnectionStatus, WsKlineData, WsOrderbookData, WsTickerData, WsTradeEntry};

/// Shared WebSocket cache, wrapped in `Arc` for concurrent access.
pub type SharedWsState = Arc<WsState>;

/// Combined market data cache (tickers, orderbooks, klines).
/// These are always read together in the status endpoint, so a single lock
/// reduces contention from 3 acquisitions to 1.
struct WsCache {
    tickers: HashMap<String, WsTickerData>,
    orderbooks: HashMap<String, WsOrderbookData>,
    klines: HashMap<String, WsKlineData>,
}

impl WsCache {
    fn new() -> Self {
        Self {
            tickers: HashMap::new(),
            orderbooks: HashMap::new(),
            klines: HashMap::new(),
        }
    }
}

/// In-memory cache updated by the background WebSocket task.
/// Read by MCP resource handlers for instant data access.
pub struct WsState {
    /// Combined market data cache (one lock for tickers + orderbooks + klines).
    /// Status endpoint reads all three — one lock acquisition instead of three.
    cache: RwLock<WsCache>,

    /// Ring buffer of recent trades — `VecDeque` enables O(1) `pop_front()` to
    /// evict old entries rather than the O(n) `drain(0..n)` on `Vec`.
    trades: RwLock<VecDeque<WsTradeEntry>>,

    /// Subscriptions and connection status (always read together in status endpoint).
    subs_and_status: RwLock<(HashSet<String>, WsConnectionStatus)>,

    /// Notifies the WS client task when subscriptions change, triggering an
    /// immediate reconnection with the updated stream set.
    subs_changed_tx: watch::Sender<()>,

    /// Counter of WS messages that failed deserialization (schema mismatches).
    /// Exposed via `tokenspot_ws_status` for diagnostics.
    dropped_messages: AtomicU64,

    /// Unix-millis timestamp of the most recent dropped WS message
    /// (`0` = never dropped). Atomic — no lock needed for a single u64;
    /// `ws_status` reads it alongside `dropped_messages`.
    last_dropped_at_ms: AtomicU64,

    /// Consecutive failed WS connect attempts (0 = last attempt succeeded).
    /// Maintained by the WS client task (reset on any successful connect);
    /// surfaced via `tokenspot_ws_status` so operators can distinguish
    /// "quiet and healthy" from "quiet and dead" under stdio's demoted logs.
    consecutive_failures: AtomicU32,
}

impl WsState {
    #[must_use]
    pub fn new() -> Self {
        let (subs_changed_tx, _subs_changed_rx) = watch::channel(());
        Self {
            cache: RwLock::new(WsCache::new()),
            trades: RwLock::new(VecDeque::new()),
            subs_and_status: RwLock::new((HashSet::new(), WsConnectionStatus::Disconnected)),
            subs_changed_tx,
            dropped_messages: AtomicU64::new(0),
            last_dropped_at_ms: AtomicU64::new(0),
            consecutive_failures: AtomicU32::new(0),
        }
    }

    #[must_use]
    pub fn shared() -> SharedWsState {
        Arc::new(Self::new())
    }

    // ── Subscriptions ───────────────────────────────────────────────

    /// Add a stream subscription. Returns `false` if at capacity.
    pub async fn add_subscription(&self, stream: &str) -> bool {
        let mut guard = self.subs_and_status.write().await;
        if guard.0.len() >= crate::mcp_tools::websocket::MAX_SUBSCRIPTIONS {
            return false;
        }
        guard.0.insert(stream.to_string());
        true
    }

    /// Bulk-add subscriptions from a list, then signal the WS task to reconnect.
    pub async fn add_subscriptions(&self, streams: &[String]) {
        {
            let mut guard = self.subs_and_status.write().await;
            for stream in streams {
                if guard.0.len() >= crate::mcp_tools::websocket::MAX_SUBSCRIPTIONS {
                    break;
                }
                guard.0.insert(stream.clone());
            }
        }
        // Notify the WS client to reconnect with the updated subscription set.
        // `let _ =` discards the error when no receiver is listening (before WS task spawns).
        let _ = self.subs_changed_tx.send(());
    }

    /// Remove a stream subscription, then signal the WS task to reconnect.
    pub async fn remove_subscription(&self, stream: &str) {
        self.subs_and_status.write().await.0.remove(stream);
        let _ = self.subs_changed_tx.send(());
    }

    /// Get all active subscription names.
    pub async fn active_subscriptions(&self) -> Vec<String> {
        self.subs_and_status.read().await.0.iter().cloned().collect()
    }

    /// Number of active subscriptions.
    pub async fn subscription_count(&self) -> usize {
        self.subs_and_status.read().await.0.len()
    }

    /// Clone the receiver end of the subscription-change notification channel.
    /// The WS client task uses this to detect subscription mutations and reconnect.
    pub fn subs_changed_receiver(&self) -> watch::Receiver<()> {
        self.subs_changed_tx.subscribe()
    }

    /// Invoke a callback for each active subscription.
    ///
    /// NOTE: despite the historical name, this DOES materialize a `Vec<String>`
    /// snapshot of the set (clone per stream) before invoking `f` — the read
    /// guard cannot be held across arbitrary user callbacks. If that ever
    /// becomes hot, switch the WS client to `active_subscriptions()` and drop
    /// this accessor.
    pub async fn for_each_subscription<F>(&self, mut f: F)
    where
        F: FnMut(&str),
    {
        let subs: Vec<String> = self.subs_and_status.read().await.0.iter().cloned().collect();
        for sub in &subs {
            f(sub);
        }
    }

    // ── Cache read accessors ────────────────────────────────────────

    /// Get the cached ticker for a trading pair.
    pub async fn get_ticker(&self, symbol: &str) -> Option<WsTickerData> {
        self.cache.read().await.tickers.get(symbol).cloned()
    }

    /// Get the cached orderbook for a trading pair.
    pub async fn get_orderbook(&self, symbol: &str) -> Option<WsOrderbookData> {
        self.cache.read().await.orderbooks.get(symbol).cloned()
    }

    /// Get the cached kline by cache key ({pair}-kline-{interval}).
    pub async fn get_kline(&self, cache_key: &str) -> Option<WsKlineData> {
        self.cache.read().await.klines.get(cache_key).cloned()
    }

    /// Get a snapshot of recent trades.
    pub async fn get_trades_snapshot(&self) -> Vec<WsTradeEntry> {
        self.trades.read().await.iter().cloned().collect()
    }

    // ── Cache write methods ─────────────────────────────────────────

    /// Insert or update a ticker entry. Respects max cache size.
    pub async fn insert_ticker(&self, key: String, val: WsTickerData, max_entries: usize) {
        let mut cache = self.cache.write().await;
        if cache.tickers.len() < max_entries || cache.tickers.contains_key(&key) {
            cache.tickers.insert(key, val);
        } else {
            tracing::warn!(
                key = %key,
                capacity = max_entries,
                "Ticker cache at capacity — new data dropped. Increase MAX_CACHE_ENTRIES or reduce subscriptions."
            );
        }
    }

    /// Insert or update an orderbook entry. Respects max cache size.
    pub async fn insert_orderbook(&self, key: String, val: WsOrderbookData, max_entries: usize) {
        let mut cache = self.cache.write().await;
        if cache.orderbooks.len() < max_entries || cache.orderbooks.contains_key(&key) {
            cache.orderbooks.insert(key, val);
        } else {
            tracing::warn!(
                key = %key,
                capacity = max_entries,
                "Orderbook cache at capacity — new data dropped. Increase MAX_CACHE_ENTRIES or reduce subscriptions."
            );
        }
    }

    /// Insert or update a kline entry. Respects max cache size.
    pub async fn insert_kline(&self, key: String, val: WsKlineData, max_entries: usize) {
        let mut cache = self.cache.write().await;
        if cache.klines.len() < max_entries || cache.klines.contains_key(&key) {
            cache.klines.insert(key, val);
        } else {
            tracing::warn!(
                key = %key,
                capacity = max_entries,
                "Kline cache at capacity — new data dropped. Increase MAX_CACHE_ENTRIES or reduce subscriptions."
            );
        }
    }

    /// Append trades to the ring buffer, keeping only the most recent entries.
    /// Uses `VecDeque::pop_front()` for O(1) eviction instead of `Vec::drain(0..n)`.
    pub async fn append_trades(&self, mut new_trades: Vec<WsTradeEntry>, max_entries: usize) {
        // Pre-trim: if the batch alone exceeds capacity, keep only the most recent entries.
        // Avoids temporarily holding 2×max_entries entries under the write lock.
        if new_trades.len() > max_entries {
            let excess = new_trades.len() - max_entries;
            new_trades.drain(..excess);
        }
        let mut trades = self.trades.write().await;
        trades.extend(new_trades);
        while trades.len() > max_entries {
            trades.pop_front();
        }
    }

    // ── Cache statistics ────────────────────────────────────────────

    pub async fn ticker_count(&self) -> usize {
        self.cache.read().await.tickers.len()
    }
    pub async fn orderbook_count(&self) -> usize {
        self.cache.read().await.orderbooks.len()
    }
    pub async fn kline_count(&self) -> usize {
        self.cache.read().await.klines.len()
    }
    pub async fn trade_count(&self) -> usize {
        self.trades.read().await.len()
    }

    // ── Diagnostic counters ─────────────────────────────────────────

    /// Increment the count of WS messages that failed deserialization
    /// and stamp the drop time.
    /// Called by `parse_and_update` when a schema mismatch is detected.
    pub fn increment_dropped(&self) {
        self.dropped_messages.fetch_add(1, Ordering::Relaxed);
        // `0` is the "never" sentinel; any real post-1970 unix-ms value is > 0.
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        self.last_dropped_at_ms.store(now, Ordering::Relaxed);
    }

    /// Number of WS messages dropped due to deserialization failures.
    pub fn dropped_count(&self) -> u64 {
        self.dropped_messages.load(Ordering::Relaxed)
    }

    /// Unix-millis timestamp of the most recent dropped WS message,
    /// or `None` if nothing was ever dropped. Milliseconds rather than
    /// ISO 8601 to stay dependency-free (no chrono) and consistent with
    /// the codebase's machine-timestamp convention (e.g. `at: i64`
    /// seconds in `WsTickerData`); any client can render it.
    pub fn last_dropped_at_ms(&self) -> Option<u64> {
        match self.last_dropped_at_ms.load(Ordering::Relaxed) {
            0 => None,
            ts => Some(ts),
        }
    }

    // ── Connection status ───────────────────────────────────────────

    /// Get the current connection status.
    pub async fn connection_status(&self) -> WsConnectionStatus {
        self.subs_and_status.read().await.1.clone()
    }

    /// Set the connection status (used by the WS client module).
    pub async fn set_connection_status(&self, status: WsConnectionStatus) {
        self.subs_and_status.write().await.1 = status;
    }

    /// Current consecutive-failed-connect streak (0 = last attempt succeeded).
    /// Single-writer (the WS client task) + lock-free read for `ws_status`.
    pub fn consecutive_failures(&self) -> u32 {
        self.consecutive_failures.load(Ordering::Relaxed)
    }

    /// Set the consecutive-failure streak (WS client task only).
    pub fn set_consecutive_failures(&self, count: u32) {
        self.consecutive_failures.store(count, Ordering::Relaxed);
    }

    /// Graceful shutdown: log cache stats, clear subscriptions,
    /// and set status to Disconnected.
    /// Call from the WS task's cancellation path.
    pub async fn shutdown(&self) {
        let tickers = self.ticker_count().await;
        let orderbooks = self.orderbook_count().await;
        let klines = self.kline_count().await;
        let trades = self.trade_count().await;
        let subs_count = self.subscription_count().await;
        let subs = self.active_subscriptions().await;
        tracing::info!(
            tickers, orderbooks, klines, trades, subs_count,
            subs = ?subs,
            "WebSocket cache shutting down — clearing subscriptions"
        );
        let mut guard = self.subs_and_status.write().await;
        guard.0.clear();
        guard.1 = WsConnectionStatus::Disconnected;
        // Fresh-start coherence: a shut-down client reports no failure streak.
        self.consecutive_failures.store(0, Ordering::Relaxed);
    }

    // ── Test-only internal accessors ─────────────────────────────────

    /// Internal: check if a ticker key exists (for tests).
    #[doc(hidden)]
    #[cfg(test)]
    pub async fn _test_ticker_contains(&self, key: &str) -> bool {
        self.cache.read().await.tickers.contains_key(key)
    }

    /// Internal: get a ticker's `last` field value (for tests).
    #[doc(hidden)]
    #[cfg(test)]
    pub async fn _test_ticker_last(&self, key: &str) -> Option<String> {
        self.cache.read().await.tickers.get(key).map(|t| t.last.clone())
    }

    /// Internal: check if an orderbook key exists (for tests).
    #[doc(hidden)]
    #[cfg(test)]
    pub async fn _test_orderbook_contains(&self, key: &str) -> bool {
        self.cache.read().await.orderbooks.contains_key(key)
    }

    /// Internal: get an orderbook entry (for tests).
    #[doc(hidden)]
    #[cfg(test)]
    pub async fn _test_orderbook_get(&self, key: &str) -> Option<WsOrderbookData> {
        self.cache.read().await.orderbooks.get(key).cloned()
    }

    /// Internal: check if a kline key exists (for tests).
    #[doc(hidden)]
    #[cfg(test)]
    pub async fn _test_kline_contains(&self, key: &str) -> bool {
        self.cache.read().await.klines.contains_key(key)
    }

    /// Internal: check if any ticker, orderbook, or kline cache is empty (for tests).
    #[doc(hidden)]
    #[cfg(test)]
    pub async fn _test_cache_is_empty(&self) -> bool {
        let cache = self.cache.read().await;
        cache.tickers.is_empty() && cache.orderbooks.is_empty() && cache.klines.is_empty()
    }

    /// Internal: get trades length (for tests).
    #[doc(hidden)]
    #[cfg(test)]
    pub async fn _test_trades_len(&self) -> usize {
        self.trades.read().await.len()
    }

    /// Internal: get subscriptions length (for tests).
    #[doc(hidden)]
    #[cfg(test)]
    pub async fn _test_subs_len(&self) -> usize {
        self.subs_and_status.read().await.0.len()
    }
}

impl Default for WsState {
    fn default() -> Self {
        // Delegate, don't duplicate: the field-by-field copy had
        // already drifted once.
        Self::new()
    }
}
