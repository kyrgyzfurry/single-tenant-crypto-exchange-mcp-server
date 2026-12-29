#![no_main]

use libfuzzer_sys::fuzz_target;

// Multi-param coverage for `url_encode_params`.
//
// The original single-pair shape (fixed key, fuzzed value) is kept — it mirrors
// production, where signed query strings use fixed parameter names and
// attacker-influenceable values. On top of it, the input is split on NUL/newline
// separators into alternating (key, value) pairs, so multi-entry vectors with
// special characters in BOTH keys and values are exercised — extending the
// original single-pair shape to the multi-entry case.

fuzz_target!(|data: &[u8]| {
    if let Ok(s) = std::str::from_utf8(data) {
        // Original shape: single pair, fixed key, fuzzed value.
        let single = vec![("key".to_string(), s.to_string())];
        let _ = single_tenant_crypto_exchange_mcp_server::url_encode_params(&single);

        // Multi-param shape — split on NUL or newline into
        // alternating (key, value) pairs; an odd trailing segment becomes a key
        // with an empty value. Both keys and values are attacker-controlled.
        let parts: Vec<&str> = s.split(['\0', '\n']).filter(|p| !p.is_empty()).collect();
        let multi: Vec<(String, String)> = parts
            .chunks(2)
            .map(|c| (c[0].to_string(), c.get(1).unwrap_or(&"").to_string()))
            .collect();
        let _ = single_tenant_crypto_exchange_mcp_server::url_encode_params(&multi);
    }
});
