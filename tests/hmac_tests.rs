use single_tenant_crypto_exchange_mcp_server::build_signature;

// Test key meeting the ≥32 byte minimum entropy policy for Hmac<Sha256>.
const TEST_SECRET: &str = "0123456789abcdef0123456789abcdef"; // 32 bytes
/// build_signature now returns Result; tests unwrap via this helper.
fn sign(secret: &str, ts: &str, uid: &str, rw: &str, payload: &str) -> String {
    build_signature(secret, ts, uid, rw, payload).expect("valid 32-byte test key")
}

/// Known test vector for HMAC-SHA256 signing.
/// Hash computed independently via Python's hmac module:
/// HMAC-SHA256(b'0123456789abcdef0123456789abcdef', b'1723464672584test-key-uid100000')
#[test]
fn hmac_known_test_vector_1() {
    // HMAC-SHA256 with known key and message
    let ts = "1723464672584";
    let key_uid = "test-key-uid";
    let recv_window = "100000";
    let payload = "";

    let sig = sign(TEST_SECRET, ts, key_uid, recv_window, payload);
    // Independently-computed test vector (Python hmac module)
    assert_eq!(
        sig, "843e875f0589e0d7b7462a84001b33a6213d48cab8ce90e84a21767e07282c10",
        "HMAC must match independently-computed test vector"
    );
    assert_eq!(sig.len(), 64, "HMAC-SHA256 signature must be 64 hex characters");
    assert!(sig.chars().all(|c| c.is_ascii_hexdigit()), "Signature must be hex");
}

#[test]
fn hmac_changes_with_different_payload() {
    let sig1 = sign(TEST_SECRET, "1000", "key1", "5000", "symbol=btcusd");
    let sig2 = sign(TEST_SECRET, "1000", "key1", "5000", "symbol=ethusd");
    assert_ne!(sig1, sig2, "Different payloads must produce different signatures");
}

#[test]
fn hmac_changes_with_different_secret() {
    let sig1 = sign("0123456789abcdef0123456789abcdef", "1000", "key1", "5000", "");
    let sig2 = sign("fedcba9876543210fedcba9876543210", "1000", "key1", "5000", "");
    assert_ne!(sig1, sig2);
}

#[test]
fn hmac_changes_with_different_timestamp() {
    let sig1 = sign(TEST_SECRET, "1000", "key1", "5000", "");
    let sig2 = sign(TEST_SECRET, "1001", "key1", "5000", "");
    assert_ne!(sig1, sig2);
}

#[test]
fn hmac_changes_with_different_recv_window() {
    let sig1 = sign(TEST_SECRET, "1000", "key1", "5000", "");
    let sig2 = sign(TEST_SECRET, "1000", "key1", "5001", "");
    assert_ne!(sig1, sig2);
}

#[test]
fn hmac_is_deterministic() {
    let sig1 = sign(TEST_SECRET, "1000", "key1", "5000", "payload");
    let sig2 = sign(TEST_SECRET, "1000", "key1", "5000", "payload");
    assert_eq!(sig1, sig2, "Same inputs must produce identical signatures");
}

#[test]
fn hmac_handles_empty_payload() {
    let sig = sign(TEST_SECRET, "1000", "key1", "5000", "");
    assert_eq!(sig.len(), 64);
}

#[test]
fn hmac_handles_large_payload() {
    let large_payload = "x".repeat(10000);
    let sig = sign(TEST_SECRET, "1000", "key1", "5000", &large_payload);
    assert_eq!(sig.len(), 64);
}

#[test]
fn hmac_output_is_lowercase_hex() {
    let sig = sign(TEST_SECRET, "1000", "key1", "5000", "test");
    // HMAC-SHA256 hex output is always lowercase
    assert!(sig.chars().all(|c| c.is_ascii_hexdigit() && !c.is_uppercase()));
}

/// Short keys (< 32 bytes) are rejected with `Err` — the `pub` API must not
/// panic.
#[test]
fn hmac_rejects_short_keys() {
    let err = build_signature("too-short", "1000", "key1", "5000", "test")
        .expect_err("short key must be rejected, not signed");
    assert!(
        err.contains("≥32 bytes"),
        "error should state the minimum entropy: {err}"
    );
}
