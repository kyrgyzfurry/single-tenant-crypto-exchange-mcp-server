#![no_main]

use libfuzzer_sys::fuzz_target;

// Hoisted runtime: building a tokio Runtime per iteration
// dominated this target's exec time (historical FUZZ_ANALYSIS perf note — record retired; see fuzz/README.md) — one per
// process now.
static RT: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();

fuzz_target!(|data: &[u8]| {
    if let Ok(s) = std::str::from_utf8(data) {
        RT.get_or_init(|| tokio::runtime::Runtime::new().unwrap())
            .block_on(async {
                let state = single_tenant_crypto_exchange_mcp_server::ws::WsState::shared();
                single_tenant_crypto_exchange_mcp_server::ws::parse_and_update(s, &state).await;
            });
    }
});
