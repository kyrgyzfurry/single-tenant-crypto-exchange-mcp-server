# Why WS Tests Live in `src/ws/`, Not `tests/`

The WebSocket parser and concurrency tests (`parser_tests.rs`, `concurrency_tests.rs`)
are embedded `#[cfg(test)]` modules rather than integration tests in `tests/`.

## Reason

These tests access private `_test_*` helper methods on `WsState`:

- `_test_ticker_contains()`
- `_test_ticker_last()`
- `_test_orderbook_contains()`
- `_test_orderbook_get()`
- `_test_kline_contains()`
- `_test_cache_is_empty()`
- `_test_trades_len()`
- `_test_subs_len()`

These methods are `#[doc(hidden)] #[cfg(test)]` and intentionally not part of the
public API. Integration tests in `tests/` cannot import them.

## Decision

Keep tests embedded. Prior versions had `tests/ws_parser_tests.rs` and
`tests/ws_concurrency_tests.rs` that were never compiled.
The embedded approach is simpler and prevents the dead-module problem.

If external test access is needed in the future, extract the helpers into a
`test-utils` feature flag.