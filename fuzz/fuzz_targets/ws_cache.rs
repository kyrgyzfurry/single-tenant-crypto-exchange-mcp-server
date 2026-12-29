#![no_main]

use libfuzzer_sys::fuzz_target;
use rust_decimal::Decimal;
use single_tenant_crypto_exchange_mcp_server::types::DecimalNumber;
use single_tenant_crypto_exchange_mcp_server::ws::types::{WsTickerData, WsTradeEntry};
use single_tenant_crypto_exchange_mcp_server::ws::WsState;

// Exercise cache capacity paths (drop-at-capacity + ring-buffer eviction).
//
// Unlike `ws_parse.rs` which creates a fresh state per iteration (so the cache never
// fills), this target pre-populates the ticker cache and trades buffer to capacity
// (MAX_CACHE_ENTRIES=100, MAX_TRADES_BUFFER=100) before parsing the fuzz input.
//
// This triggers two paths that `ws_parse.rs` can never reach:
// 1. `insert_ticker` drop-at-capacity branch — new unique ticker keys are dropped.
// 2. `append_trades` `pop_front()` eviction — the ring buffer evicts oldest entries.

const CACHE_CAPACITY: usize = 100;

fn sample_ticker(i: usize) -> WsTickerData {
    WsTickerData {
        low: format!("low_{i}"),
        high: format!("high_{i}"),
        last: format!("last_{i}"),
        rlast: format!("rlast_{i}"),
        at: i as i64,
        open: format!("open_{i}"),
        base_volume: format!("bvol_{i}"),
        quote_volume: format!("qvol_{i}"),
        sell: format!("sell_{i}"),
        buy: format!("buy_{i}"),
        price_change_percent: format!("pcp_{i}"),
        market_cap: DecimalNumber(Decimal::from(i as i64)),
    }
}

fn sample_trade(i: usize) -> WsTradeEntry {
    WsTradeEntry {
        tid: i as i64,
        market: format!("pair{i}"),
        trade_type: "buy".to_string(),
        date: i as i64,
        amount: format!("amt_{i}"),
        price: format!("price_{i}"),
        volume: format!("vol_{i}"),
        ask: format!("ask_{i}"),
        bid: format!("bid_{i}"),
    }
}

// Hoisted runtime: building a tokio Runtime per iteration
// dominated this target's exec time (historical FUZZ_ANALYSIS perf note — record retired; see fuzz/README.md) — one per
// process now.
static RT: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();

fuzz_target!(|data: &[u8]| {
    if let Ok(s) = std::str::from_utf8(data) {
        RT.get_or_init(|| tokio::runtime::Runtime::new().unwrap()).block_on(async {
            let state = WsState::shared();

            // Pre-fill ticker cache to capacity — any new unique ticker key in the
            // fuzz input will hit the drop-at-capacity branch in `insert_ticker`.
            for i in 0..CACHE_CAPACITY {
                state
                    .insert_ticker(format!("seedpair{i}"), sample_ticker(i), CACHE_CAPACITY)
                    .await;
            }

            // Pre-fill trades ring buffer to capacity — any valid trades message in
            // the fuzz input will trigger `pop_front()` eviction in `append_trades`.
            let seed_trades: Vec<WsTradeEntry> =
                (0..CACHE_CAPACITY).map(sample_trade).collect();
            state.append_trades(seed_trades, CACHE_CAPACITY).await;

            // Now parse the fuzz input. If it's a valid JSON message with a ticker
            // key not in the seed set, the drop branch is exercised. If it contains
            // trades, eviction is exercised. Either way, no panic should occur.
            single_tenant_crypto_exchange_mcp_server::ws::parse_and_update(s, &state).await;
        });
    }
});
