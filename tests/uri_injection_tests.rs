use single_tenant_crypto_exchange_mcp_server::reject_path_traversal;

#[test]
fn reject_path_traversal_rejects_dot_dot() {
    let result = reject_path_traversal("tokenspot://market/../../../etc/passwd");
    assert!(result.is_err());
    let err = format!("{:?}", result.unwrap_err());
    assert!(
        err.contains("suspicious") || err.contains("path"),
        "Error should mention suspicious path patterns"
    );
}

#[test]
fn reject_path_traversal_rejects_tilde() {
    let result = reject_path_traversal("tokenspot://market/~/.ssh/id_rsa");
    assert!(result.is_err());
}

#[test]
fn reject_path_traversal_rejects_backslash() {
    let result = reject_path_traversal("tokenspot://market/..\\..\\windows\\system32");
    assert!(result.is_err());
}

#[test]
fn reject_path_traversal_rejects_null_byte() {
    let result = reject_path_traversal("tokenspot://market/btcusd\0extra");
    assert!(result.is_err());
}

#[test]
fn reject_path_traversal_accepts_normal_uri() {
    let result = reject_path_traversal("tokenspot://market/btcusd");
    assert!(result.is_ok(), "Normal URIs should be accepted");
}

#[test]
fn reject_path_traversal_accepts_path_with_dots() {
    // Single dots in path are fine (e.g., "tokenspot://market/btc.usd")
    let result = reject_path_traversal("tokenspot://market/btc.usdt");
    assert!(result.is_ok(), "Single dots in path names should be accepted");
}

#[test]
fn reject_path_traversal_rejects_double_protocol() {
    let result = reject_path_traversal("tokenspot://market/btcusd://extra");
    assert!(result.is_err(), "Double protocol separator should be rejected");
}

// ── Integrated percent-encoded traversal ─────────────────────────────────────
// `percent_decode` itself is unit-tested in `mcp_resources` and fuzzed via the
// `path_traversal` cargo-fuzz target; these pin the integrated guard instead:
// the DECODED form is what gets checked. The guard decodes exactly once —
// double-encoded input (`%252e` → `%2e`) survives the guard by design and is
// safe here because every downstream consumer (prefix strip, symbol
// validation) works on the RAW, still-encoded URI.

#[test]
fn reject_path_traversal_rejects_encoded_dot_dot_slash() {
    // "%2e%2e%2f" decodes to "../"
    let result = reject_path_traversal("tokenspot://market/%2e%2e%2fetc/passwd");
    assert!(result.is_err(), "encoded ../ must be caught after decoding");
}

#[test]
fn reject_path_traversal_rejects_uppercase_encoded_traversal() {
    // "%2E%2E%5C" decodes to "..\" — hex_val accepts A–F as well as a–f
    let result = reject_path_traversal("tokenspot://market/%2E%2E%5Cwindows");
    assert!(result.is_err(), "uppercase hex must decode and be caught");
}

#[test]
fn reject_path_traversal_rejects_encoded_null_byte() {
    // "%00" decodes to NUL
    let result = reject_path_traversal("tokenspot://market/btcusdt%00extra");
    assert!(result.is_err(), "encoded NUL must be caught after decoding");
}

#[test]
fn reject_path_traversal_accepts_benign_percent_encoding() {
    // "btc%2eusdt" decodes to "btc.usdt" — single dots are legal path names
    let result = reject_path_traversal("tokenspot://market/btc%2eusdt");
    assert!(result.is_ok(), "benign encoding must not over-block");
}
