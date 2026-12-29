use single_tenant_crypto_exchange_mcp_server::Secret;

#[test]
fn secret_expose_returns_correct_string() {
    let secret = Secret::new("my-api-secret-value".to_string());
    assert_eq!(secret.expose(), "my-api-secret-value");
}

// This test deliberately reads freed memory (use-after-free) to
// observe zeroization. Under recent nightly toolchains with std UB-precondition
// checks, `from_raw_parts(..).to_vec()` aborts when the allocator reuses the
// just-freed same-size region for the new Vec (`copy_nonoverlapping` src == dst
// violates the non-overlap precondition). The technique is inherently unsound
// as written; kept for opt-in runs on toolchains/allocators where it behaves.
// See fuzz/README.md (Status & Open Items) for the program record.
#[test]
#[ignore = "reads freed memory - UB under nightly UB-checks when the allocator reuses the region; run explicitly via --ignored"]
fn secret_drop_zeroizes_memory() {
    // Allocate a String on the heap and capture a raw pointer to its buffer
    let original = "super-secret-token-12345".to_string();
    let ptr = original.as_ptr();
    let len = original.len();

    // Wrap in Arc<Secret> and drop it (use try_unwrap to get the inner Secret back)
    {
        let arc_secret = Secret::new(original);
        let secret = match std::sync::Arc::try_unwrap(arc_secret) {
            Ok(s) => s,
            Err(_) => panic!("should be the only owner of the Arc<Secret>"),
        };
        drop(secret);
    } // Secret::drop() fires here, zeroizing the heap buffer

    // Re-read the memory at the original pointer.
    // SAFETY: The String was allocated with `len` bytes. After Drop,
    // the memory is freed but may still be readable (use-after-free for testing).
    // This is acceptable in a test that verifies zeroization behavior.
    let bytes: Vec<u8> = unsafe { std::slice::from_raw_parts(ptr, len).to_vec() };

    // All bytes should be zero (within reasonable allowance for allocator reuse)
    let non_zero_count = bytes.iter().filter(|&&b| b != 0).count();
    assert!(
        non_zero_count <= len / 4, // allow up to 25% non-zero (allocator may reuse)
        "Expected most bytes to be zeroized, but {} of {} bytes are non-zero. \
         Raw bytes: {:?}",
        non_zero_count,
        len,
        &bytes[..std::cmp::min(len, 32)]
    );
}

#[test]
fn secret_arc_clone_is_refcount_bump_not_data_copy() {
    let original = Secret::new("secret-value".to_string());
    let cloned = std::sync::Arc::clone(&original);
    // Both should expose the same value via the same underlying allocation
    assert_eq!(original.expose(), "secret-value");
    assert_eq!(cloned.expose(), "secret-value");
    // Same allocation — pointers are identical (Arc, not data copy)
    assert_eq!(original.as_ptr(), cloned.as_ptr());
}

#[test]
fn secret_is_empty_returns_true_for_empty() {
    let secret = Secret::new("".to_string());
    assert!(secret.is_empty());
    assert_eq!(secret.len(), 0);
    // Should not panic on drop
    drop(secret);
}

#[test]
fn secret_accepts_unicode() {
    let secret = Secret::new("🔑secret-ключ-密码".to_string());
    assert_eq!(secret.expose(), "🔑secret-ключ-密码");
    drop(secret); // zeroization should handle multi-byte chars
}
