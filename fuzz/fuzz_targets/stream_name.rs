#![no_main]

use libfuzzer_sys::fuzz_target;

// Fuzz the WebSocket stream-name validator → URL builder pair.
// `validate_stream_name` (src/ws/client.rs) is the WS-side twin of `reject_path_traversal`:
// the guard that keeps attacker-controlled stream names out of `build_url`'s
// `?stream=…` query construction. Production only builds URLs from validated
// names, so the primary path mirrors that order: validate first, build only when
// valid. A second, unconditional `build_url` call covers the defense-in-depth
// concern (NICE_TO_HAVE): any future relaxation of the validator — or a new
// caller that skips validation — must still never panic on arbitrary input.

const BASE_URL: &str = "wss://stream.tokenspot.example";

fuzz_target!(|data: &[u8]| {
    if let Ok(s) = std::str::from_utf8(data) {
        // Production path: only validated stream names reach build_url.
        if single_tenant_crypto_exchange_mcp_server::ws::client::validate_stream_name(s) {
            let url = single_tenant_crypto_exchange_mcp_server::ws::build_url(BASE_URL, &[s.to_string()]);
            // Property check: a validated name must round-trip verbatim into the URL —
            // no re-encoding surprises that could alter which stream is subscribed.
            assert!(url.contains(s), "validated stream name must appear verbatim in built URL");
        }

        // Defense-in-depth: build_url must never panic even on raw unvalidated input
        // (both as a stream value and, more adversarially, as the base URL).
        let _ = single_tenant_crypto_exchange_mcp_server::ws::build_url(s, &[s.to_string()]);
    }
});
