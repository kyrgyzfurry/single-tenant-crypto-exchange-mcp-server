//! WebSocket cache benchmarks.
//!
//! `hmac_bench` was previously the only benchmarked path. These cover the
//! three hot WS ingest shapes (`parse_and_update`) and the two cache read
//! paths behind `tokenspot://market/*` resources.
//!
//! Setup (runtime + state population) lives OUTSIDE `b.iter` — the
//! measurement covers message parsing / lock+clone only (m10: never
//! benchmark setup; mirrors the fuzz-runtime-hoisting lesson).

use criterion::{Criterion, criterion_group, criterion_main};
use single_tenant_crypto_exchange_mcp_server::ws::{WsState, parse_and_update};
use std::hint::black_box; // criterion 0.8 deprecated its re-export in favor of std

fn ticker_message(pair: &str) -> String {
    format!(
        r#"{{"{pair}.ticker":{{"low":"64000.25","high":"66000.5","last":"65000.125","rlast":"65001","at":1757000000,"open":"64500","base_volume":"1234.5678","quote_volume":"80234567.89","sell":"65000.5","buy":"64999.75","price_change_percent":"0.78","market_cap":1284500000.0}}}}"#
    )
}

fn kline_message(pair: &str, interval: &str) -> String {
    format!(
        r#"{{"{pair}-kline-{interval}":{{"close":"65000.5","high":"65100.75","low":"64900.25","open":"64950","time":1757000000,"volume":"123.456789"}}}}"#
    )
}

fn orderbook_message(pair: &str) -> String {
    let entry = |price: i32| format!(r#"{{"price":"{price}.5","volume":"10.25","amount":"2.5","factor":"1"}}"#);
    format!(
        r#"{{"{pair}.orderbook":{{"ask":[{},{}],"bid":[{},{}]}}}}"#,
        entry(101),
        entry(102),
        entry(99),
        entry(98)
    )
}

fn trades_message() -> String {
    // Braces are literal here (no interpolation) — single, not doubled.
    r#"{"ext_markets.trades":{"trades":[{"tid":1,"market":"btcusdt","type":"buy","date":1757000000,"amount":"0.5","price":"65000","volume":"32500","ask":"65000.5","bid":"64999.5"}]}}"#
        .to_string()
}

fn bench_ws_cache(c: &mut Criterion) {
    // One runtime for the whole suite — never inside b.iter.
    let rt = tokio::runtime::Runtime::new().expect("tokio runtime for benches");

    // ── Ingest: parse_and_update ────────────────────────────────────────

    c.bench_function("ws_parse_and_update/ticker", |b| {
        let state = WsState::shared();
        let msg = ticker_message("btcusdt");
        b.iter(|| {
            rt.block_on(parse_and_update(black_box(&msg), black_box(&state)));
        });
    });

    c.bench_function("ws_parse_and_update/kline", |b| {
        let state = WsState::shared();
        let msg = kline_message("btcusdt", "1m");
        b.iter(|| {
            rt.block_on(parse_and_update(black_box(&msg), black_box(&state)));
        });
    });

    c.bench_function("ws_parse_and_update/orderbook", |b| {
        let state = WsState::shared();
        let msg = orderbook_message("btcusdt");
        b.iter(|| {
            rt.block_on(parse_and_update(black_box(&msg), black_box(&state)));
        });
    });

    c.bench_function("ws_parse_and_update/trades", |b| {
        let state = WsState::shared();
        let msg = trades_message();
        b.iter(|| {
            rt.block_on(parse_and_update(black_box(&msg), black_box(&state)));
        });
    });

    // ── Reads: resource-facing cache getters ────────────────────────────
    // Populate once by parsing representative messages, then measure the
    // read-lock + clone cost paid by every resource access.

    {
        let state = WsState::shared();
        rt.block_on(async {
            parse_and_update(&ticker_message("btcusdt"), &state).await;
            parse_and_update(&orderbook_message("btcusdt"), &state).await;
        });

        c.bench_function("ws_get_ticker/hit", |b| {
            b.iter(|| {
                let _ = rt.block_on(state.get_ticker(black_box("btcusdt")));
            });
        });

        c.bench_function("ws_get_ticker/miss", |b| {
            b.iter(|| {
                let _ = rt.block_on(state.get_ticker(black_box("nosuchpair")));
            });
        });

        c.bench_function("ws_get_orderbook/hit", |b| {
            b.iter(|| {
                let _ = rt.block_on(state.get_orderbook(black_box("btcusdt")));
            });
        });
    }
}

criterion_group!(benches, bench_ws_cache);
criterion_main!(benches);
