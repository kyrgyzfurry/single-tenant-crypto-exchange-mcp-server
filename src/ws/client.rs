use super::state::SharedWsState;
use super::types::*;

use crate::exchange::{env_names, urls};
use futures_util::{SinkExt, StreamExt};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::watch;
use tokio_tungstenite::tungstenite::protocol::Message;
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, info, warn};

const DEFAULT_WS_URL: &str = urls::WS_BASE_URL;
const WS_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const RECONNECT_BASE_DELAY: Duration = Duration::from_secs(1);
const MAX_RECONNECT_DELAY: Duration = Duration::from_secs(30);
const MAX_TRADES_BUFFER: usize = 100;
/// Maximum entries per cache map (tickers, orderbooks, klines). Prevents unbounded growth.
const MAX_CACHE_ENTRIES: usize = 100;
/// Maximum WS message payload (bytes). Larger messages are dropped.
const MAX_WS_MESSAGE_SIZE: usize = 65536;
/// Maximum number of top-level keys in a WS message. Messages with more keys are dropped.
const MAX_WS_MESSAGE_KEYS: usize = 100;
/// Client-side idle timeout: if no message arrives within this duration, send a ping
/// to detect stale connections (TCP half-open, proxy drops, etc.).
const WS_IDLE_TIMEOUT: Duration = Duration::from_secs(60);
/// Consecutive failed connect attempts before the escalation line fires
/// (`warn!` on http, `debug!` on stdio; and again every
/// `WS_FAILURE_REESCALATE_EVERY`-th failure).
const WS_FAILURE_ESCALATION_THRESHOLD: u32 = 3;
/// Re-escalation cadence once past the threshold — one warn per outage window,
/// never per event (per-event lines are stdio-demoted lifecycle chatter).
const WS_FAILURE_REESCALATE_EVERY: u32 = 10;

/// Validate a WebSocket stream name.
/// Rejects streams containing characters that could interfere with URL construction.
/// Allowed: alphanumeric, underscore, hyphen, dot.
pub fn validate_stream_name(stream: &str) -> bool {
    if stream.is_empty() {
        return false;
    }
    stream
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.')
}

/// Kline intervals supported by the TokenSpot WebSocket API (officially
/// documented). The REST kline endpoint supports 12 periods;
/// the WS subset is narrower. Undocumented intervals connect but never
/// deliver data: per the official docs, the WS server never returns errors
/// for bad pairs/intervals — it may simply not send data.
pub const WS_KLINE_INTERVALS: [&str; 6] = ["1m", "5m", "15m", "1h", "4h", "1d"];

/// Parse a kline subscription key into (pair, interval).
/// Returns `None` if the key doesn't match the expected `{pair}-kline-{interval}` format
/// where `pair` is alphanumeric and both parts are non-empty.
pub(crate) fn parse_kline_key(key: &str) -> Option<(&str, &str)> {
    let (pair, rest) = key.split_once("-kline-")?;
    if pair.is_empty() || !pair.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    if rest.is_empty() {
        return None;
    }
    Some((pair, rest))
}

/// Parse an incoming WS text message and update the cache.
/// Message keys are dynamic (e.g., "ethbwp.ticker", "btcusdt-kline-1m").
pub async fn parse_and_update(text: &str, state: &SharedWsState) {
    // Defense-in-depth: drop messages larger than 64KB
    if text.len() > MAX_WS_MESSAGE_SIZE {
        debug!(
            text_len = text.len(),
            max = MAX_WS_MESSAGE_SIZE,
            "WS message exceeds size limit, dropping"
        );
        return;
    }

    let Ok(json): Result<serde_json::Value, _> = serde_json::from_str(text) else {
        debug!(text_len = text.len(), "Failed to parse WS message as JSON");
        return;
    };

    let serde_json::Value::Object(obj) = json else { return };

    // Defense-in-depth: guard against messages with excessive key count
    if obj.len() > MAX_WS_MESSAGE_KEYS {
        debug!(
            key_count = obj.len(),
            max = MAX_WS_MESSAGE_KEYS,
            "WS message has too many keys, dropping"
        );
        return;
    }

    for (key, value) in obj {
        // Parse ticker: "{pair}.ticker"
        if let Some(pair) = key.strip_suffix(".ticker") {
            if let Ok(data) = serde_json::from_value::<WsTickerData>(value) {
                debug!(pair, "Updated ticker cache");
                state.insert_ticker(pair.to_string(), data, MAX_CACHE_ENTRIES).await;
            } else {
                debug!(pair, "Ticker data failed deserialization — schema mismatch");
                state.increment_dropped();
            }
        }
        // Parse orderbook: "{pair}.orderbook"
        else if let Some(pair) = key.strip_suffix(".orderbook") {
            if let Ok(data) = serde_json::from_value::<WsOrderbookData>(value) {
                debug!(pair, "Updated orderbook cache");
                state.insert_orderbook(pair.to_string(), data, MAX_CACHE_ENTRIES).await;
            } else {
                debug!(pair, "Orderbook data failed deserialization — schema mismatch");
                state.increment_dropped();
            }
        }
        // Parse kline: "{pair}-kline-{interval}" or "{pair}-kline-{interval}.kline-{interval}"
        else if let Some((_pair, _interval)) = parse_kline_key(&key) {
            // Normalize: "btcusd-kline-1m.kline-1m" → "btcusd-kline-1m"
            let cache_key = key
                .rsplit_once(".kline-")
                .map_or(key.clone(), |(base, _)| base.to_string());
            if let Ok(data) = serde_json::from_value::<WsKlineData>(value) {
                debug!(key = %cache_key, "Updated kline cache");
                state.insert_kline(cache_key, data, MAX_CACHE_ENTRIES).await;
            } else {
                debug!(key, "Kline data failed deserialization — schema mismatch");
                state.increment_dropped();
            }
        }
        // Parse trades: "ext_markets.trades"
        else if key == "ext_markets.trades" {
            if let Ok(data) = serde_json::from_value::<WsTradesData>(value) {
                state.append_trades(data.trades, MAX_TRADES_BUFFER).await;
                let count = state.trade_count().await;
                debug!(count, "Updated trades cache");
            } else {
                debug!("Trade data failed deserialization — schema mismatch");
                state.increment_dropped();
            }
        }
        // Unknown message key — skip
        else {
            debug!(key, "Unhandled WS message key");
        }
    }
}

/// Add up to 50% random jitter to a delay to spread reconnect storms.
///
/// Uses an atomic PRNG state seeded from the wall clock, producing
/// decorrelated jitter values even when multiple clients restart
/// simultaneously. No external randomization dependency.
/// (Seeding is race-free via
/// `compare_exchange`; the arithmetic lives in the pure `jitter_with`
/// so it is deterministically unit-testable.)
fn with_jitter(delay: Duration) -> Duration {
    static STATE: AtomicU64 = AtomicU64::new(0);
    // Initialize once; compare_exchange ensures only the first observer
    // wins the seed write (L17 TOCTOU fix — plain store could let a
    // later reader's fetch_add race an earlier seed overwrite).
    if STATE.load(Ordering::Relaxed) == 0 {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_micros() as u64;
        let _ = STATE.compare_exchange(0, seed | 1, Ordering::Relaxed, Ordering::Relaxed);
    }
    // Splitmix-finalized counter — fast, thread-safe, no external deps.
    let val = STATE.fetch_add(1, Ordering::Relaxed) + 1;
    let rand = mix_u64(val);
    jitter_with(delay, rand)
}

/// Pure jitter computation: adds `rand % (millis/2)` milliseconds.
/// Extracted for deterministic testing.
///
/// Range: 0 .. millis/2 (i.e. up to +50%). The parentheses make the
/// modulo bound explicit — the old `rand % millis / 2` relied on `%`
/// binding tighter than `/` (L17).
fn jitter_with(delay: Duration, rand: u64) -> Duration {
    let millis = (delay.as_millis().max(1)) as u64;
    let jitter_ms = rand % (millis / 2).max(1);
    delay + Duration::from_millis(jitter_ms)
}

/// Splitmix64-style finalizer — decorrelates sequential counter values.
fn mix_u64(val: u64) -> u64 {
    let x = val.wrapping_mul(0x9E3779B97F4A7C15);
    let y = (x ^ (x >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    let z = (y ^ (y >> 27)).wrapping_mul(0x94D049BB133111EB);
    z ^ (z >> 31)
}

/// Percent-encode a stream name for the WS query string.
/// RFC 3986 unreserved characters pass through; everything else is encoded —
/// defense-in-depth behind `validate_stream_name`, which already restricts
/// the charset to alphanumerics, `_`, `-`, `.`.
fn encode_stream_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Build the full WS URL from base URL and stream subscriptions.
pub fn build_url(base_url: &str, streams: &[String]) -> String {
    // Normalize the base: a trailing '/' would otherwise produce a double
    // slash ("wss://host//?..."), which some gateways reject
    //.
    let base = base_url.trim_end_matches('/');
    let query: String = streams
        .iter()
        .map(|s| format!("stream={}", encode_stream_component(s)))
        .collect::<Vec<_>>()
        .join("&");
    format!("{base}/?{query}")
}

/// Log a WebSocket message at `error` level for HTTP transport or `debug` level for stdio transport.
/// Logging is safe — all three call sites use static string literals.
///
/// In stdio mode, some MCP clients treat any stderr output as a fatal server error,
/// so WS reconnect noise is suppressed to `debug!()` (hidden at default `RUST_LOG=info`).
/// In HTTP transport mode, WS errors are visible at `error!()` for observability.
macro_rules! ws_transport_log {
    ($stdio_mode:expr, $($arg:tt)*) => {
        if $stdio_mode {
            debug!($($arg)*);
        } else {
            error!($($arg)*);
        }
    };
}

/// Log a WebSocket lifecycle event at `info` level for HTTP transport or
/// `debug` level for stdio transport — the informational sibling of
/// `ws_transport_log!` (errors: error↔debug). Connect/close/reconnect/liveness
/// lines are routine churn, not failures: their outcome is queryable via
/// `tokenspot_ws_status`, so under stdio (where MCP clients may display or
/// misread stderr) they join the error-class lines in demotion. A *sustained*
/// failure still surfaces through the escalation line
/// (`should_escalate_failures`) — `warn!` on http, `debug!` on stdio (a
/// stdio client may display stderr in place of the server description; the
/// streak is in-band via `tokenspot_ws_status`) — never through per-event spam.
macro_rules! ws_lifecycle_log {
    ($stdio_mode:expr, $($arg:tt)*) => {
        if $stdio_mode {
            debug!($($arg)*);
        } else {
            info!($($arg)*);
        }
    };
}

/// Liveness threshold: a connection is declared dead once no
/// inbound frame (including pongs) has arrived for `2 × WS_IDLE_TIMEOUT` —
/// i.e. at least one liveness ping has gone unanswered. A bare `Ping::send`
/// success proves nothing: a half-open TCP peer accepts writes into the void.
fn liveness_deadline_exceeded(idle_for: Duration) -> bool {
    idle_for >= 2 * WS_IDLE_TIMEOUT
}

/// Escalation cadence: fire the escalation line once when the streak crosses
/// the threshold, then every `WS_FAILURE_REESCALATE_EVERY`-th failure — one
/// line per sustained outage window (`warn!` on http, `debug!` on stdio —
/// stdio clients may display stderr in place of the server description). Pure for
/// deterministic testing, mirroring `jitter_with`'s extraction pattern.
fn should_escalate_failures(consecutive_failures: u32) -> bool {
    consecutive_failures == WS_FAILURE_ESCALATION_THRESHOLD
        || (consecutive_failures > WS_FAILURE_ESCALATION_THRESHOLD
            && consecutive_failures.is_multiple_of(WS_FAILURE_REESCALATE_EVERY))
}

/// Run the WebSocket client as a background task.
/// Connects to the TokenSpot WS endpoint, reads messages, and updates the cache.
/// Auto-reconnects with exponential backoff on disconnection.
///
/// # Arguments
/// * `state` - Shared WebSocket cache state
/// * `cancel` - Cancellation token for graceful shutdown
/// * `stdio_mode` - When `true`, WS connection/reconnection messages are logged at `debug`
///   level to avoid MCP client stderr interference (some clients treat any stderr output
///   as a fatal error): error-class lines via `ws_transport_log!` (error→debug) and
///   informational lifecycle lines via `ws_lifecycle_log!` (info→debug). A sustained
///   reconnect failure still escalates once per outage window (`warn` on http,
///   `debug` on stdio — the streak is in-band via `tokenspot_ws_status`).
///   When `false` (HTTP transport), errors use `error` and lifecycle lines `info`
///   for full observability.
pub async fn run_ws_client(
    state: SharedWsState,
    mut subs_changed_rx: watch::Receiver<()>,
    cancel: CancellationToken,
    stdio_mode: bool,
) {
    let base_url = env_names::WS_URL.get().unwrap_or_else(|_| DEFAULT_WS_URL.to_string());
    if !base_url.starts_with("wss://") {
        tracing::warn!(
            url = %base_url,
            "{} does not use 'wss://' — data is transmitted unencrypted. This is insecure in production.",
            env_names::WS_URL
        );
    }

    let mut reconnect_delay = RECONNECT_BASE_DELAY;
    // Consecutive failed connect attempts (reset on any success). Mirrored
    // into WsState for `tokenspot_ws_status`; drives the escalation warn.
    let mut consecutive_failures: u32 = 0;

    loop {
        // Read current subscriptions without cloning the entire set
        let mut streams: Vec<String> = Vec::new();
        state.for_each_subscription(|s| streams.push(s.to_string())).await;

        if streams.is_empty() {
            // No subscriptions — wait and retry
            state.set_connection_status(WsConnectionStatus::Disconnected).await;
            debug!("No WS subscriptions, waiting...");
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(5)) => continue,
                _ = cancel.cancelled() => break,
            }
        }

        let url = build_url(&base_url, &streams);
        state.set_connection_status(WsConnectionStatus::Connecting).await;
        ws_lifecycle_log!(stdio_mode, url = %url, "Connecting to WebSocket...");

        let connect_result = tokio::select! {
            result = tokio::time::timeout(WS_CONNECT_TIMEOUT, tokio_tungstenite::connect_async(&url)) => {
                match result {
                    Ok(r) => r,
                    Err(_) => {
                        ws_transport_log!(stdio_mode, "WS connection timed out after {:?}", WS_CONNECT_TIMEOUT);
                        Err(tokio_tungstenite::tungstenite::Error::Io(
                            std::io::Error::new(std::io::ErrorKind::TimedOut, "connection timed out"),
                        ))
                    }
                }
            }
            () = cancel.cancelled() => {
                info!("WS client cancelled during connect");
                break;
            }
        };

        let (mut ws_stream, response) = match connect_result {
            Ok(r) => r,
            Err(e) => {
                ws_transport_log!(stdio_mode, "WS connection failed: {e}");
                consecutive_failures += 1;
                state.set_consecutive_failures(consecutive_failures);
                if should_escalate_failures(consecutive_failures) {
                    // Demoted on stdio (stderr-fatal class: a stdio client
                    // displayed these lines in place of the server
                    // DESCRIPTION during a sustained outage).
                    // The streak is already surfaced IN-BAND via
                    // `tokenspot_ws_status` (consecutive_failures + drop
                    // diagnostics) — stderr was a client-polluting duplicate.
                    // HTTP transport keeps the warn (no protocol risk there).
                    if stdio_mode {
                        debug!(
                            consecutive_failures,
                            last_error = %e,
                            "WebSocket reconnect failing repeatedly — cached market data may be stale"
                        );
                    } else {
                        warn!(
                            consecutive_failures,
                            last_error = %e,
                            "WebSocket reconnect failing repeatedly — cached market data may be stale"
                        );
                    }
                }
                state
                    .set_connection_status(WsConnectionStatus::Failed(e.to_string()))
                    .await;
                // Exponential backoff with jitter
                tokio::select! {
                    _ = tokio::time::sleep(with_jitter(reconnect_delay)) => {
                        reconnect_delay = (reconnect_delay * 2).min(MAX_RECONNECT_DELAY);
                        continue;
                    }
                    _ = cancel.cancelled() => break,
                }
            }
        };

        ws_lifecycle_log!(stdio_mode, status = response.status().as_u16(), "WebSocket connected");
        state.set_connection_status(WsConnectionStatus::Connected).await;
        reconnect_delay = RECONNECT_BASE_DELAY; // Reset on successful connect
        consecutive_failures = 0;
        state.set_consecutive_failures(0);
        let mut was_clean_close = false;
        let mut msg_count: u64 = 0;
        let mut last_msg_reset = Instant::now();
        // Last time ANY inbound frame arrived (including pongs) — liveness
        // bookkeeping for the idle-timeout arm.
        let mut last_activity = Instant::now();

        // Message loop
        loop {
            tokio::select! {
                msg = ws_stream.next() => {
                    // Any successfully received frame — including Pong/Ping
                    // control frames — proves the peer is alive.
                    if msg.as_ref().is_some_and(|r| r.is_ok()) {
                        last_activity = Instant::now();
                    }
                    match msg {
                        Some(Ok(Message::Text(text))) => {
                            // Passive rate monitoring — never drops messages, only warns
                            msg_count += 1;
                            if last_msg_reset.elapsed() >= Duration::from_secs(1) {
                                if msg_count > 1000 {
                                    warn!(msg_count, "High WS message rate — possible flood");
                                }
                                msg_count = 0;
                                last_msg_reset = Instant::now();
                            }
                            parse_and_update(&text, &state).await;
                        }
                        Some(Ok(Message::Ping(data))) => {
                            debug!("WS ping received, sending pong");
                            let _ = ws_stream.send(Message::Pong(data)).await;
                        }
                        Some(Ok(Message::Close(frame))) => {
                            ws_lifecycle_log!(stdio_mode, frame = ?frame, "WS connection closed by server");
                            was_clean_close = true;
                            break; // Reconnect
                        }
                        Some(Err(e)) => {
                            ws_transport_log!(stdio_mode, "WS stream error: {e}");
                            break; // Reconnect
                        }
                        None => {
                            ws_lifecycle_log!(stdio_mode, "WS stream ended");
                            break; // Reconnect
                        }
                        Some(Ok(Message::Binary(data))) => {
                            debug!(len = data.len(), "WS binary message received (not parsed)");
                        }
                        Some(Ok(_)) => {} // Pong, Frame — expected control frames
                    }
                }
                _ = tokio::time::sleep(WS_IDLE_TIMEOUT) => {
                    // Pong-verified liveness: a successfully
                    // sent ping proves nothing — a half-open TCP peer (proxy
                    // drop, NAT timeout) accepts writes into the void. Only
                    // an inbound frame refreshes `last_activity`; if nothing
                    // has arrived for two idle windows (≥1 unanswered ping),
                    // declare the connection dead and reconnect.
                    let idle_for = last_activity.elapsed();
                    if liveness_deadline_exceeded(idle_for) {
                        ws_lifecycle_log!(
                            stdio_mode,
                            idle_for = ?idle_for,
                            "No WS traffic (incl. pongs) — declaring connection dead, reconnecting"
                        );
                        break;
                    }
                    ws_lifecycle_log!(
                        stdio_mode,
                        idle_for = ?idle_for,
                        "No WS message for {WS_IDLE_TIMEOUT:?}, sending liveness ping"
                    );
                    if ws_stream.send(Message::Ping(vec![].into())).await.is_err() {
                        ws_lifecycle_log!(stdio_mode, "Ping send failed — reconnecting");
                        break;
                    }
                }
                _ = subs_changed_rx.changed() => {
                    ws_transport_log!(stdio_mode, "Subscriptions changed, reconnecting with updated set");
                    let _ = ws_stream.close(None).await;
                    break; // Falls through to reconnect with new subs
                }
                _ = cancel.cancelled() => {
                    info!("WS client shutting down");
                    let _ = ws_stream.close(None).await;
                    state.shutdown().await;
                    return;
                }
            }
        }

        // Disconnected — update status and reconnect
        state.set_connection_status(WsConnectionStatus::Reconnecting).await;
        let delay = if was_clean_close {
            Duration::from_millis(200) // Fast reconnect for expected server resets (~60s keepalive)
        } else {
            reconnect_delay
        };
        ws_lifecycle_log!(
            stdio_mode,
            delay_ms = delay.as_millis(),
            clean_close = was_clean_close,
            "Reconnecting WS..."
        );

        tokio::select! {
            _ = tokio::time::sleep(with_jitter(delay)) => {
                if !was_clean_close {
                    reconnect_delay = (reconnect_delay * 2).min(MAX_RECONNECT_DELAY);
                }
                // On clean close: keep reconnect_delay at base (not exponential)
            }
            _ = cancel.cancelled() => break,
        }
    }

    state.shutdown().await;
    info!("WS client task stopped");
}

#[cfg(test)]
mod liveness_tests {
    use super::liveness_deadline_exceeded;
    use std::time::Duration;

    #[test]
    fn freshly_active_connection_is_not_dead() {
        assert!(!liveness_deadline_exceeded(Duration::from_secs(0)));
        assert!(!liveness_deadline_exceeded(Duration::from_secs(59)));
    }

    #[test]
    fn one_idle_window_is_not_yet_dead() {
        // Exactly one idle window (60s): the first liveness ping has just been
        // sent — a pong may still be in flight. Grace period, not death.
        assert!(!liveness_deadline_exceeded(Duration::from_secs(60)));
        assert!(!liveness_deadline_exceeded(Duration::from_secs(119)));
    }

    #[test]
    fn two_idle_windows_declares_dead() {
        // A ping sent at the 60s mark went unanswered through 120s → dead.
        assert!(liveness_deadline_exceeded(Duration::from_secs(120)));
        assert!(liveness_deadline_exceeded(Duration::from_secs(300)));
    }
}

/// Escalation-cadence tests for the extracted-pure predicate (the
/// `jitter_with` pattern). Option C's contract: silent below the threshold,
/// one warn at exactly 3 consecutive failures, then quiet until every 10th
/// failure re-fires it — one stderr line per outage window, never per event.
#[cfg(test)]
mod escalation_tests {
    use super::should_escalate_failures;

    #[test]
    fn below_threshold_never_escalates() {
        assert!(!should_escalate_failures(0));
        assert!(!should_escalate_failures(1));
        assert!(!should_escalate_failures(2));
    }

    #[test]
    fn exactly_the_threshold_escalates_once() {
        assert!(should_escalate_failures(3));
    }

    #[test]
    fn between_reescalations_stays_quiet() {
        for n in 4..10 {
            assert!(!should_escalate_failures(n), "streak {n} must stay quiet");
        }
        for n in 11..20 {
            assert!(!should_escalate_failures(n), "streak {n} must stay quiet");
        }
    }

    #[test]
    fn every_tenth_failure_past_threshold_reescalates() {
        assert!(should_escalate_failures(10));
        assert!(should_escalate_failures(20));
        assert!(should_escalate_failures(30));
    }
}

/// Deterministic tests for the extracted-pure
/// jitter arithmetic and the kline key parser (previously untested).
#[cfg(test)]
mod jitter_and_parse_tests {
    use super::{jitter_with, parse_kline_key, with_jitter};
    use std::time::Duration;

    // ── jitter_with (pure) ────────────────────────────────────────────

    #[test]
    fn jitter_zero_random_adds_nothing() {
        assert_eq!(jitter_with(Duration::from_millis(100), 0), Duration::from_millis(100));
    }

    #[test]
    fn jitter_is_bounded_by_half_the_delay() {
        // The modulo bound is EXCLUSIVE: `rand % (millis/2)` ∈ 0..millis/2,
        // so rand == millis/2 wraps to zero jitter and the maximum reachable
        // jitter is millis/2 - 1 (49 for a 100ms delay).
        assert_eq!(jitter_with(Duration::from_millis(100), 50), Duration::from_millis(100));
        assert_eq!(jitter_with(Duration::from_millis(100), 49), Duration::from_millis(149));
        assert_eq!(
            jitter_with(Duration::from_millis(100), u64::MAX),
            Duration::from_millis(100 + (u64::MAX % 50))
        );
        // Never negative, never exceeds +50%.
        for rand in [0u64, 1, 7, 25, 49, 50, 51, 12345, u64::MAX] {
            let out = jitter_with(Duration::from_millis(100), rand);
            assert!(
                out >= Duration::from_millis(100) && out <= Duration::from_millis(150),
                "rand {rand} -> {out:?}"
            );
        }
    }

    #[test]
    fn jitter_sub_millisecond_delay_stays_at_delay() {
        // millis floor is 1 → bound (1/2).max(1) = 1 → rand % 1 == 0.
        assert_eq!(
            jitter_with(Duration::from_micros(500), u64::MAX),
            Duration::from_micros(500)
        );
    }

    #[test]
    fn with_jitter_never_exceeds_half_plus_base() {
        // End-to-end over the atomic PRNG: always within (delay, delay + 50%].
        let delay = Duration::from_millis(1000);
        for _ in 0..1000 {
            let out = with_jitter(delay);
            assert!(
                out >= delay && out <= delay + Duration::from_millis(500),
                "out of range: {out:?}"
            );
        }
    }

    // ── parse_kline_key ───────────────────────────────────────────────

    #[test]
    fn parse_kline_key_extracts_pair_and_interval() {
        assert_eq!(parse_kline_key("btcusdt-kline-1m"), Some(("btcusdt", "1m")));
        assert_eq!(parse_kline_key("btc-kline-4h"), Some(("btc", "4h")));
        // Live-observed nested form: the cache-key normalization strips the
        // suffix BEFORE parse is consulted, but parsing tolerates it.
        assert_eq!(
            parse_kline_key("btcusd-kline-1m.kline-1m"),
            Some(("btcusd", "1m.kline-1m"))
        );
    }

    #[test]
    fn parse_kline_key_rejects_non_kline_keys() {
        assert_eq!(parse_kline_key("btcusdt"), None);
        assert_eq!(parse_kline_key("btcusdt.ticker"), None);
        assert_eq!(parse_kline_key("ext_markets.trades"), None);
        assert_eq!(parse_kline_key("btcusdt.orderbook"), None);
    }

    #[test]
    fn parse_kline_key_rejects_malformed_kline_keys() {
        assert_eq!(parse_kline_key("-kline-1m"), None); // empty pair
        assert_eq!(parse_kline_key("btc!usdt-kline-1m"), None); // non-alphanumeric pair
        assert_eq!(parse_kline_key("btcusdt-kline-"), None); // empty interval
        assert_eq!(parse_kline_key("btc-usdt-kline-1m"), None); // hyphen in pair
    }
}
