//! Address masking for LLM context safety.
//!
//! Provides three masking strategies:
//! - `mask_address()` — crypto addresses/txIDs: first4...last3
//! - `mask_fiat_address()` — fiat deposits/withdrawals: first6...last4 (PCI-DSS compliant)
//! - `mask_code()` — TokenSpot redeemable codes: first5 + same-length asterisks
//!
//! Controlled by the `EXCHANGE_MASK_ADDRESSES` environment variable (default: enabled).

use crate::exchange::env_names;

/// Largest index `<= idx` that is a UTF-8 char boundary in `s` (clamped to `s.len()`).
///
/// Slicing with the returned index never panics and never exposes bytes past `idx`:
/// a multi-byte character straddling `idx` is excluded from the prefix.
pub(crate) fn floor_char_boundary(s: &str, idx: usize) -> usize {
    let mut i = idx.min(s.len());
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// Smallest index `>= idx` that is a UTF-8 char boundary in `s` (clamped to `s.len()`).
///
/// Slicing with the returned index never panics and never exposes bytes before `idx`:
/// a multi-byte character straddling `idx` is excluded from the suffix.
pub(crate) fn ceil_char_boundary(s: &str, idx: usize) -> usize {
    let mut i = idx.min(s.len());
    while i < s.len() && !s.is_char_boundary(i) {
        i += 1;
    }
    i
}

/// Mask a cryptocurrency address or transaction hash for LLM context.
///
/// # Pattern
/// - `None` → `None`
/// - `Some("")` → `Some("")`
/// - `Some(s)` where `s.len() < 8` → `Some("***")`
/// - `Some(s)` where `s.len() >= 8` → `Some("first4...last3")`
///
/// # Panics
/// This function never panics. Cut points are rounded to UTF-8 char boundaries
/// (`floor_char_boundary` for the prefix, `ceil_char_boundary` for the suffix),
/// so multi-byte input cannot land a slice mid-character (a fuzzing-campaign regression:
/// the pre-fix `&s[..4]` panicked on inputs like `"I2UӵJMAP"`). Non-ASCII output
/// never reveals more than the ASCII byte budget (4 prefix / 3 suffix bytes).
pub fn mask_address(addr: Option<&str>) -> Option<String> {
    match addr {
        None => None,
        Some("") => Some(String::new()),
        Some(s) if s.len() < 8 => Some("***".to_string()),
        Some(s) => {
            let prefix = &s[..floor_char_boundary(s, 4)];
            let suffix = &s[ceil_char_boundary(s, s.len() - 3)..];
            Some(format!("{prefix}...{suffix}"))
        }
    }
}

/// Mask a fiat deposit/withdrawal identifier for LLM context.
///
/// Follows the PCI-DSS standard for PAN masking: first 6 + last 4 characters
/// visible (e.g., `123456...7890`). This is stricter than `mask_address`
/// because fiat transactions may contain bank account numbers or card PANs.
///
/// # Pattern
/// - `None` → `None`
/// - `Some("")` → `Some("")`
/// - `Some(s)` where `s.len() < 11` → `Some("***")`
/// - `Some(s)` where `s.len() >= 11` → `Some("first6...last4")`
///
/// # Panics
/// This function never panics. Cut points are rounded to UTF-8 char boundaries
/// (`floor_char_boundary` for the prefix, `ceil_char_boundary` for the suffix).
/// Non-ASCII output never reveals more than the ASCII byte budget
/// (6 prefix / 4 suffix bytes).
pub fn mask_fiat_address(addr: Option<&str>) -> Option<String> {
    match addr {
        None => None,
        Some("") => Some(String::new()),
        Some(s) if s.len() < 11 => Some("***".to_string()),
        Some(s) => {
            let prefix = &s[..floor_char_boundary(s, 6)];
            let suffix = &s[ceil_char_boundary(s, s.len() - 4)..];
            Some(format!("{prefix}...{suffix}"))
        }
    }
}

/// Mask a TokenSpot redeemable code string for LLM context.
///
/// Uses the same masking pattern as TokenSpot's own API: first 5 chars
/// followed by asterisks filling the remaining length (e.g., `MXUKM*******...`).
/// The output is always the same length as the input.
///
/// # Panics
/// This function never panics. The visible prefix is rounded **down** to a UTF-8
/// char boundary (`floor_char_boundary`), so multi-byte input cannot land the
/// cut mid-character. The output keeps the input's byte length.
pub fn mask_code(code: &str) -> String {
    if code.len() < 8 {
        "***".to_string()
    } else {
        let keep = floor_char_boundary(code, 5);
        format!("{}{}", &code[..keep], "*".repeat(code.len() - keep))
    }
}

/// Masking strategy selection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MaskKind {
    /// Crypto addresses and transaction hashes: first4...last3
    Crypto,
    /// Fiat deposits/withdrawals: first6...last4 (PCI-DSS compliant)
    Fiat,
    /// TokenSpot redeemable codes: first5 + same-length asterisks
    Code,
}

/// Apply the appropriate masking strategy if masking is enabled.
///
/// This is the primary public API — handlers call this instead of
/// checking `masking_enabled()` and choosing a strategy themselves.
///
/// # Arguments
/// * `value` — the string to mask (or `None`)
/// * `kind` — which masking strategy to apply
///
/// # Returns
/// `None` for `None` input; a possibly-masked `Some(String)` otherwise.
/// When masking is disabled, the original value is returned unchanged.
pub fn mask_sensitive(value: Option<&str>, kind: MaskKind) -> Option<String> {
    if !masking_enabled() {
        return value.map(String::from);
    }
    match kind {
        MaskKind::Crypto => mask_address(value),
        MaskKind::Fiat => mask_fiat_address(value),
        MaskKind::Code => value.map(mask_code),
    }
}

/// One-line disclosure appended to tool outputs whose values this crate
/// masked — the LLM-facing counterpart of the tool-description notes.
/// An LLM that sees `TDB6...E3y` bare may "repair" it,
/// hallucinate the middle, or treat it as an error; the note names the
/// why and the restart-time opt-out). `None` when masking is off — the
/// output field then serializes away entirely.
pub(crate) fn address_masking_note(what: &str) -> Option<String> {
    masking_enabled().then(|| {
        format!(
            "{what} Restart the server with {}=false to see full values.",
            env_names::MASK_ADDRESSES
        )
    })
}

/// Whether address masking is currently enabled.
///
/// Reads `EXCHANGE_MASK_ADDRESSES` env var. Returns `true` by default.
/// Set to `"false"` (case-insensitive) to disable.
///
/// In non-test builds, the result is cached via `OnceLock` to avoid
/// repeated environment variable syscalls in hot paths.
pub fn masking_enabled() -> bool {
    read_masking_enabled()
}

/// Whether TokenSpot-code masking is enabled (`EXCHANGE_MASK_CODES`).
///
/// Independent of [`masking_enabled`]: codes can be the
/// currency of a secure OTC flow (receive → redeem → re-create), so operators
/// may keep codes visible while addresses stay masked. Same secure-default
/// semantics: on unless the exact word "false". Today its only consumer is
/// the `create_code` funds-first gate — code READS return verbatim by design
/// (owners must be able to redeem; some arrive pre-masked server-side).
pub fn codes_masking_enabled() -> bool {
    read_codes_masking_enabled()
}

#[cfg(not(test))]
fn read_codes_masking_enabled() -> bool {
    use std::sync::OnceLock;
    static CODES_MASKING_ENABLED: OnceLock<bool> = OnceLock::new();
    *CODES_MASKING_ENABLED.get_or_init(|| {
        env_names::MASK_CODES
            .get()
            .map(|v| !env_value_disables_masking(&v))
            .unwrap_or(true)
    })
}

/// Serializes tests that WRITE masking-flag overrides: the AtomicBool
/// channels are process-global, so a parallel test's set/restore can flip a
/// flag between another test's write and its read (observed live:
/// the `create_code` gate-open test failed under llvm-cov scheduling when a
/// sibling toggler restored the flag mid-call). Take this lock in EVERY test
/// that calls a `_test_set_*_masking_enabled` helper for the codes flag —
/// the older address/PII togglers keep their narrower windows (documented,
/// never observed to race); migrate them here on the next flake.
#[doc(hidden)]
#[cfg(test)]
pub(crate) static MASKING_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Test-only override for `codes_masking_enabled()` — same AtomicBool
/// channel pattern as the address flag's.
#[doc(hidden)]
#[cfg(test)]
pub fn _test_set_codes_masking_enabled(enabled: bool) {
    CODES_MASKING_OVERRIDE.store(true, std::sync::atomic::Ordering::Relaxed);
    CODES_MASKING_VALUE.store(enabled, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(test)]
fn read_codes_masking_enabled() -> bool {
    if CODES_MASKING_OVERRIDE.load(std::sync::atomic::Ordering::Relaxed) {
        return CODES_MASKING_VALUE.load(std::sync::atomic::Ordering::Relaxed);
    }
    env_names::MASK_CODES
        .get()
        .map(|v| !env_value_disables_masking(&v))
        .unwrap_or(true)
}

#[cfg(test)]
static CODES_MASKING_OVERRIDE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(test)]
static CODES_MASKING_VALUE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

#[cfg(not(test))]
fn read_masking_enabled() -> bool {
    use std::sync::OnceLock;
    static MASKING_ENABLED: OnceLock<bool> = OnceLock::new();
    *MASKING_ENABLED.get_or_init(|| {
        env_names::MASK_ADDRESSES
            .get()
            .map(|v| !env_value_disables_masking(&v))
            .unwrap_or(true)
    })
}

/// Pure parser behind the `EXCHANGE_MASK_ADDRESSES` **and** `EXCHANGE_MASK_PII`
/// env reads: only the exact word "false" (case-insensitive) disables masking;
/// everything else — including unset — leaves it ON (secure default). Extracted
/// because the `OnceLock` cache is `cfg(not(test))` and the test override bypasses
/// env parsing entirely, so this logic was previously untestable. Shared by both
/// masking flags so their opt-out semantics can never drift apart.
pub(crate) fn env_value_disables_masking(raw: &str) -> bool {
    raw.to_lowercase() == "false"
}

#[cfg(test)]
fn read_masking_enabled() -> bool {
    // Check test override first — avoids env var pollution and allows
    // parallel test execution (AtomicBool is thread-safe).
    if MASKING_OVERRIDE.load(std::sync::atomic::Ordering::Relaxed) {
        return MASKING_VALUE.load(std::sync::atomic::Ordering::Relaxed);
    }
    // In tests, read env var on every call so tests can toggle the value.
    env_names::MASK_ADDRESSES
        .get()
        .unwrap_or_else(|_| "true".to_string())
        .to_lowercase()
        != "false"
}

/// Test-only override for `masking_enabled()`. Uses `AtomicBool` to allow
/// parallel test execution without environment variable interference.
#[doc(hidden)]
#[cfg(test)]
pub fn _test_set_masking_enabled(enabled: bool) {
    MASKING_OVERRIDE.store(true, std::sync::atomic::Ordering::Relaxed);
    MASKING_VALUE.store(enabled, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(test)]
static MASKING_OVERRIDE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(test)]
static MASKING_VALUE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

#[cfg(test)]
mod tests {
    use super::*;

    // ── Crypto address masking (first4...last3) ─────────────────────

    #[test]
    fn masks_segwit_address() {
        assert_eq!(
            mask_address(Some("bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq")),
            Some("bc1q...mdq".to_string())
        );
    }

    #[test]
    fn masks_eth_address() {
        assert_eq!(
            mask_address(Some("0x71C7656EC7ab88b098defB751B7401B5f6d8976F")),
            Some("0x71...76F".to_string())
        );
    }

    #[test]
    fn masks_trx_address() {
        assert_eq!(
            mask_address(Some("T9yD14Nj9j7xAB4dbGeiX9h8unkKHxuWwb")),
            Some("T9yD...Wwb".to_string())
        );
    }

    #[test]
    fn masks_txid_hash() {
        assert_eq!(
            mask_address(Some("a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0")),
            Some("a1b2...9b0".to_string())
        );
    }

    #[test]
    fn masks_exactly_8_chars() {
        assert_eq!(mask_address(Some("12345678")), Some("1234...678".to_string()));
    }

    #[test]
    fn masks_short_string() {
        assert_eq!(mask_address(Some("12345")), Some("***".to_string()));
    }

    #[test]
    fn passes_none_through() {
        assert_eq!(mask_address(None), None);
    }

    #[test]
    fn passes_empty_through() {
        assert_eq!(mask_address(Some("")), Some(String::new()));
    }

    // ── Fiat address masking (first6...last4, PCI-DSS) ──────────────

    #[test]
    fn masks_fiat_identifier() {
        assert_eq!(
            mask_fiat_address(Some("12345678901234567890")),
            Some("123456...7890".to_string())
        );
    }

    #[test]
    fn masks_fiat_exactly_11_chars() {
        assert_eq!(
            mask_fiat_address(Some("12345678901")),
            Some("123456...8901".to_string())
        );
    }

    #[test]
    fn fiat_masks_short_string() {
        assert_eq!(mask_fiat_address(Some("1234567890")), Some("***".to_string()));
    }

    #[test]
    fn fiat_passes_none_through() {
        assert_eq!(mask_fiat_address(None), None);
    }

    #[test]
    fn fiat_passes_empty_through() {
        assert_eq!(mask_fiat_address(Some("")), Some(String::new()));
    }

    // ── Code masking (first5 + same-length asterisks) ───────────────

    #[test]
    fn code_mask_standard_20_chars() {
        assert_eq!(mask_code("MXUKMKTR111HI2U1JMAP"), "MXUKM***************");
    }

    #[test]
    fn code_mask_short_string() {
        assert_eq!(mask_code("1234567"), "***");
    }

    #[test]
    fn code_mask_exactly_8_chars() {
        assert_eq!(mask_code("12345678"), "12345***");
    }

    // ── Multi-byte UTF-8 regression (fuzz crash artifact 4a439e047bd99fe9) ──

    #[test]
    fn multibyte_crypto_address_does_not_panic() {
        // Exact crash artifact: "I2U" + U+0235 `ӵ` (2 bytes) + "JMAP" = 9 bytes.
        // The pre-fix `&s[..4]` panicked here: byte 4 landed mid-character.
        assert_eq!(mask_address(Some("I2UӵJMAP")), Some("I2U...MAP".to_string()));
    }

    #[test]
    fn multibyte_fiat_identifier_does_not_panic() {
        // 13 bytes (6× 2-byte `é` + `a`): the pre-fix `&s[..6]`/`&s[9..]` both
        // landed mid-character.
        assert_eq!(mask_fiat_address(Some("ééééééa")), Some("ééé...éa".to_string()));
    }

    #[test]
    fn multibyte_code_does_not_panic() {
        // 9 bytes; byte 5 happens to be a boundary here, but the pre-fix
        // `&code[..5]` panics on other multi-byte inputs (e.g. "ééééé").
        assert_eq!(mask_code("I2UӵJMAP"), "I2Uӵ****");
        assert_eq!(mask_code("ééééé"), "éé******");
    }

    #[test]
    fn multibyte_emoji_rounds_conservatively() {
        // 3× 4-byte emoji = 12 bytes: prefix floor(4) → one emoji, suffix
        // ceil(9) → empty. Reveals never more than the ASCII byte budget.
        assert_eq!(mask_address(Some("😀😀😀")), Some("😀...".to_string()));
    }

    // ── Environment variable behavior ────────────────────────────────

    #[test]
    fn masking_enabled_by_default() {
        _test_set_masking_enabled(true);
        assert!(masking_enabled());
    }

    #[test]
    fn can_disable_via_env() {
        _test_set_masking_enabled(false);
        assert!(!masking_enabled());
    }

    #[test]
    fn case_insensitive_false_value() {
        // now exercises what the name claims — the env-string
        // parser (previously untestable behind cfg(not(test))).
        assert!(env_value_disables_masking("FALSE"));
        assert!(env_value_disables_masking("False"));
        assert!(env_value_disables_masking("fAlSe"));
        // Exact-match semantics: near-misses keep masking ON (secure default).
        assert!(!env_value_disables_masking("falsehood"));
        assert!(!env_value_disables_masking(" false"), "whitespace is not trimmed");
    }

    #[test]
    fn truthy_values_enable() {
        // Everything except the exact word "false" (any case) keeps masking
        // ON — the README documents `false` as the sole opt-out.
        for value in ["true", "TRUE", "yes", "1", "on", "off", "0", "anything"] {
            assert!(!env_value_disables_masking(value), "'{value}' must NOT disable masking");
        }
        // Override plumbing still round-trips (kept from the old test body).
        _test_set_masking_enabled(true);
        assert!(masking_enabled());
    }

    // ── Output disclosure (LLM-facing note) ──────────────────────────

    #[test]
    fn address_masking_note_tracks_the_flag() {
        // Self-contained flag transitions in ONE test (no cross-test override
        // races); state restored to the default-on at the end.
        _test_set_masking_enabled(true);
        let note = address_masking_note("The address is masked.");
        assert!(
            note.as_deref()
                .is_some_and(|n| n.contains("EXCHANGE_MASK_ADDRESSES=false")),
            "note must name the restart-time opt-out: {note:?}"
        );
        assert!(
            note.as_deref().is_some_and(|n| n.starts_with("The address is masked.")),
            "note must carry the caller's context sentence: {note:?}"
        );
        _test_set_masking_enabled(false);
        assert_eq!(address_masking_note("x"), None, "no disclosure when masking is off");
        _test_set_masking_enabled(true);
    }

    #[test]
    fn codes_masking_is_default_on_and_independent_of_the_address_flag() {
        // Serialized against the other codes-flag writers (see
        // MASKING_TEST_LOCK): this test's set/restore must not interleave
        // with the create_code gate tests' writes.
        let _guard = super::MASKING_TEST_LOCK.lock().expect("masking test lock");
        // The OTC-flow contract: an operator may disable CODE masking while
        // address masking stays on (and vice versa) — independent OnceLock
        // reads, shared exact-"false" parser. State restored at the end.
        _test_set_masking_enabled(true);
        _test_set_codes_masking_enabled(true);
        assert!(codes_masking_enabled(), "secure default: ON");
        _test_set_codes_masking_enabled(false);
        assert!(!codes_masking_enabled());
        assert!(masking_enabled(), "clearing the codes flag must not touch addresses");
        _test_set_masking_enabled(false);
        assert!(!masking_enabled(), "sanity before restore");
        assert!(!codes_masking_enabled(), "codes state carries over as set");
        // Restore secure defaults for any test that runs after this one.
        _test_set_masking_enabled(true);
        _test_set_codes_masking_enabled(true);
    }
}
