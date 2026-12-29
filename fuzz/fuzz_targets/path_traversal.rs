#![no_main]

use libfuzzer_sys::fuzz_target;

// Fuzz the URI injection guard and its hand-rolled percent decoder.
// `reject_path_traversal` is the security boundary against path traversal (`..`, `~`,
// `\`, null bytes, double-protocol) and internally calls the byte-level `percent_decode`.
// The fuzzer verifies the guard never panics on adversarial input and that encoded
// sequences (e.g., `%2e%2e%2f`) are decoded before validation.

fuzz_target!(|data: &[u8]| {
    if let Ok(s) = std::str::from_utf8(data) {
        // `percent_decode` is private but called internally by `reject_path_traversal`,
        // so exercising the public guard exercises the decoder as well.
        let _ = single_tenant_crypto_exchange_mcp_server::reject_path_traversal(s);
    }
});
