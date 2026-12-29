//! PII masking for LLM context safety.
//!
//! Covers the personal-data fields the TokenSpot API actually returns — the
//! field set was verified against api-docs.tokenspot.com (full
//! docs audit; record in CONTRIBUTING → Security architecture):
//!
//! | Field | Endpoint(s) | Strategy |
//! |---|---|---|
//! | `AccountInfo.email` | `GET /account/info` | [`mask_email`] |
//! | `AccountInfo.nickname` | `GET /account/info` | [`mask_name`] |
//! | `ApiKeyInfo.name` | `GET /account/api_key` | [`mask_name`] |
//! | `ApiKeyInfo.network_mask` | `GET /account/api_key` | [`mask_network_mask`] |
//! | `TokenSpotCode.client_id` | all five `/code/*` endpoints | [`mask_user_id`] |
//!
//! The docs audit found **no** phone or Telegram `screen_name`
//! fields anywhere in the documented response surface, and undocumented
//! fields are dropped by serde at deserialization (response structs have no
//! `deny_unknown_fields`), so they never reach tool output — the *implicit
//! firewall*. If a docs revision adds such fields, model + mask them in the
//! same change. No speculative strategies are
//! implemented for fields that do not exist.
//!
//! Controlled by `EXCHANGE_MASK_PII` (default: enabled; exact `"false"` to
//! disable) — independent of `EXCHANGE_MASK_ADDRESSES`, which keeps covering
//! wallet/bank addresses, txids, and code strings.
//!
//! Deliberately NOT masked: `uid` — the API-key/account identifier is the
//! signing identity (`TS-API-API-KEY`) and an operational handle for key
//! management; masking it breaks operator workflows. It is a pseudonymous
//! identifier, not direct PII.

use crate::exchange::env_names;
use crate::types::{AccountInfo, ApiKeyInfo, TokenSpotCode};

use super::address_masker::{ceil_char_boundary, env_value_disables_masking, floor_char_boundary};

// ── Strategies ────────────────────────────────────────────────────────────────

/// Mask an email address for LLM context.
///
/// # Pattern
/// - `None` → `None`; empty → `***@***`
/// - local part: first character + `***`
/// - domain: `***` + the TLD (last dot-separated label) when one exists
///
/// Examples: `bailey@casper-rodriguez.co` → `b***@***.co`; `a@b` → `a***@***`.
///
/// # Panics
/// This function never panics. The local-part cut is rounded **down** to a
/// UTF-8 char boundary (`floor_char_boundary`) — a multi-byte first character
/// is hidden entirely (floor reaches byte 0), never sliced mid-byte.
pub fn mask_email(addr: Option<&str>) -> Option<String> {
    let s = addr?;
    let (local, domain) = match s.split_once('@') {
        Some((l, d)) => (l, d),
        None => (s, ""),
    };
    let local_masked = if local.is_empty() {
        "***".to_string()
    } else {
        let keep = floor_char_boundary(local, 1);
        format!("{}***", &local[..keep])
    };
    // Keep only the TLD — the registrable domain is itself personal data.
    let domain_masked = match domain.rsplit_once('.') {
        Some((_, tld)) if !tld.is_empty() => format!("***.{tld}"),
        _ => "***".to_string(),
    };
    Some(format!("{local_masked}@{domain_masked}"))
}

/// Mask a display name / label (account nickname, API-key name) for LLM context.
///
/// Each whitespace-separated token keeps its first character + `***`
/// (e.g., `"Fernande"` → `F***`, `"John Doe"` → `John`-style two-token names
/// mask per token). Hyphenated labels such as `"Lotlux-Namfix-8274"` are a
/// single token → `L***`.
///
/// # Panics
/// This function never panics. Cuts are rounded down to UTF-8 char boundaries
/// — a multi-byte first character is hidden entirely, never sliced mid-byte.
pub fn mask_name(name: Option<&str>) -> Option<String> {
    let s = name?;
    Some(
        s.split_whitespace()
            .map(|token| {
                let keep = floor_char_boundary(token, 1);
                format!("{}***", &token[..keep])
            })
            .collect::<Vec<_>>()
            .join(" "),
    )
}

/// Mask a client identifier (TokenSpot code `client_id`) for LLM context.
///
/// # Pattern
/// - `None` → `None`
/// - `len < 5` → `***` (nothing meaningful left to keep)
/// - otherwise → `first2...last2` (leaks at most 4 characters)
///
/// # Panics
/// This function never panics. Cuts are rounded to UTF-8 char boundaries
/// (down for the prefix, up for the suffix).
pub fn mask_user_id(id: Option<&str>) -> Option<String> {
    let s = id?;
    if s.len() < 5 {
        return Some("***".to_string());
    }
    let prefix = &s[..floor_char_boundary(s, 2)];
    let suffix = &s[ceil_char_boundary(s, s.len() - 2)..];
    Some(format!("{prefix}...{suffix}"))
}

/// Mask an API-key IP allowlist (`network_mask`) for LLM context.
///
/// The docs show comma-separated CIDR lists, IPv4 and IPv6
/// (e.g. `"214.147.64.188/24,e6d8:…:d2c7/125"`). Each entry's address part is
/// replaced with `***` while the prefix length is preserved — the operationally
/// useful fact ("is this key IP-locked, and how tightly?") survives; the
/// client's actual addresses do not. An entry without a `/len` suffix masks
/// entirely.
///
/// # Panics
/// This function never panics (pure splitting/formatting, no slicing).
pub fn mask_network_mask(mask: Option<&str>) -> Option<String> {
    let s = mask?;
    if s.is_empty() {
        return Some(String::new());
    }
    Some(
        s.split(',')
            .map(|entry| match entry.split_once('/') {
                Some((_, len)) if !len.is_empty() => format!("***/{len}"),
                _ => "***".to_string(),
            })
            .collect::<Vec<_>>()
            .join(","),
    )
}

// ── Flag plumbing (mirrors address_masker's EXCHANGE_MASK_ADDRESSES) ────────

/// Whether PII masking is currently enabled.
///
/// Reads the `EXCHANGE_MASK_PII` env var. Returns `true` by default.
/// Set to the exact word `"false"` (case-insensitive) to disable — the same
/// parser and near-miss semantics as `EXCHANGE_MASK_ADDRESSES` (near-misses
/// like `" false"`, `"1"`, `"falsehood"` keep masking ON — secure default).
///
/// In non-test builds, the result is cached via `OnceLock` to avoid repeated
/// environment syscalls in hot paths.
pub fn pii_masking_enabled() -> bool {
    read_pii_masking_enabled()
}

#[cfg(not(test))]
fn read_pii_masking_enabled() -> bool {
    use std::sync::OnceLock;
    static PII_MASKING_ENABLED: OnceLock<bool> = OnceLock::new();
    *PII_MASKING_ENABLED.get_or_init(|| {
        env_names::MASK_PII
            .get()
            .map(|v| !env_value_disables_masking(&v))
            .unwrap_or(true)
    })
}

#[cfg(test)]
fn read_pii_masking_enabled() -> bool {
    // Test override first — avoids env var pollution and allows parallel
    // test execution (AtomicBool is thread-safe). Mirrors address_masker.
    if PII_MASKING_OVERRIDE.load(std::sync::atomic::Ordering::Relaxed) {
        return PII_MASKING_VALUE.load(std::sync::atomic::Ordering::Relaxed);
    }
    // Same shared parser as the non-test path — the two cfgs must never
    // disagree about what "false" means.
    env_names::MASK_PII
        .get()
        .map(|v| !env_value_disables_masking(&v))
        .unwrap_or(true)
}

/// Test-only override for `pii_masking_enabled()`. Atomic to allow parallel
/// test execution without environment-variable interference.
#[doc(hidden)]
#[cfg(test)]
pub fn _test_set_pii_enabled(enabled: bool) {
    PII_MASKING_OVERRIDE.store(true, std::sync::atomic::Ordering::Relaxed);
    PII_MASKING_VALUE.store(enabled, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(test)]
static PII_MASKING_OVERRIDE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(test)]
static PII_MASKING_VALUE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

// ── Output disclosure ─────────────────────────────────────────────────────────

/// One-line disclosure appended to tool outputs whose identity fields this
/// crate masked — the PII twin of [`super::address_masker::address_masking_note`].
/// `None` when PII masking is off (the output field then serializes away).
pub(crate) fn pii_masking_note(what: &str) -> Option<String> {
    pii_masking_enabled().then(|| {
        format!(
            "{what} Restart the server with {}=false to see full values.",
            env_names::MASK_PII
        )
    })
}

// ── In-place masking trait ────────────────────────────────────────────────────

/// In-place PII masking for API response structs carrying personal data.
///
/// Implementations check [`pii_masking_enabled`] internally and are no-ops
/// when the flag is off, so every tool call site stays a single statement —
/// the same auditable-exposure-point discipline as `mask_sensitive`.
pub trait PiiMask {
    /// Mask the personal-data fields of this value in place.
    fn mask_pii(&mut self);
}

impl PiiMask for AccountInfo {
    fn mask_pii(&mut self) {
        if !pii_masking_enabled() {
            return;
        }
        if let Some(m) = mask_email(Some(&self.email)) {
            self.email = m;
        }
        if let Some(m) = mask_name(self.nickname.as_deref()) {
            self.nickname = Some(m);
        }
    }
}

impl PiiMask for ApiKeyInfo {
    fn mask_pii(&mut self) {
        if !pii_masking_enabled() {
            return;
        }
        if let Some(m) = mask_name(Some(&self.name)) {
            self.name = m;
        }
        if let Some(m) = mask_network_mask(Some(&self.network_mask)) {
            self.network_mask = m;
        }
    }
}

impl PiiMask for TokenSpotCode {
    fn mask_pii(&mut self) {
        if !pii_masking_enabled() {
            return;
        }
        self.client_id = mask_user_id(self.client_id.as_deref());
    }
}

impl PiiMask for Vec<TokenSpotCode> {
    fn mask_pii(&mut self) {
        if !pii_masking_enabled() {
            return;
        }
        for code in self.iter_mut() {
            code.mask_pii();
        }
    }
}

// ── Unit tests ────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    // ── mask_email ───────────────────────────────────────────────────────

    #[test]
    fn email_masks_local_and_domain() {
        // Docs example value (api-docs → Информация об аккаунте).
        assert_eq!(
            mask_email(Some("bailey@casper-rodriguez.co")),
            Some("b***@***.co".to_string())
        );
        assert_eq!(mask_email(Some("a@b")), Some("a***@***".to_string()));
        // Multi-label domain keeps ONLY the TLD.
        assert_eq!(mask_email(Some("x@mail.co.uk")), Some("x***@***.uk".to_string()));
    }

    #[test]
    fn email_without_at_masks_as_local_only() {
        assert_eq!(mask_email(Some("not-an-email")), Some("n***@***".to_string()));
    }

    #[test]
    fn email_empty_and_none() {
        assert_eq!(mask_email(Some("")), Some("***@***".to_string()));
        assert_eq!(mask_email(Some("@dom.com")), Some("***@***.com".to_string()));
        assert_eq!(mask_email(None), None);
    }

    #[test]
    fn email_multibyte_local_part_never_panics() {
        // 4-byte emoji as the local part's first char: floor(1) rounds DOWN
        // to byte 0, so nothing is kept — strictly more conservative than a
        // single ASCII char would be, and never a mid-byte slice.
        assert_eq!(
            mask_email(Some("🔑user@example.test")),
            Some("***@***.test".to_string())
        );
    }

    // ── mask_name ────────────────────────────────────────────────────────

    #[test]
    fn name_single_token_first_char_only() {
        assert_eq!(mask_name(Some("Fernande")), Some("F***".to_string()));
        // Docs example API-key label — one hyphenated token.
        assert_eq!(mask_name(Some("Lotlux-Namfix-8274")), Some("L***".to_string()));
    }

    #[test]
    fn name_masks_per_whitespace_token() {
        assert_eq!(mask_name(Some("John Doe")), Some("J*** D***".to_string()));
        assert_eq!(mask_name(Some("  spaced   out  ")), Some("s*** o***".to_string()));
    }

    #[test]
    fn name_empty_and_none() {
        assert_eq!(mask_name(Some("")), Some(String::new()));
        assert_eq!(mask_name(None), None);
    }

    #[test]
    fn name_multibyte_first_char_hides_entirely() {
        // floor(1) on a 2-byte first char rounds to byte 0: the whole
        // character is hidden (never sliced mid-byte) — conservative by design.
        assert_eq!(mask_name(Some("Женя")), Some("***".to_string()));
        // ASCII first chars still keep one character.
        assert_eq!(mask_name(Some("bЖеня")), Some("b***".to_string()));
    }

    // ── mask_user_id ─────────────────────────────────────────────────────

    #[test]
    fn user_id_keeps_first2_last2() {
        // Docs example client_id (code create).
        assert_eq!(mask_user_id(Some("67577999427")), Some("67...27".to_string()));
    }

    #[test]
    fn user_id_short_becomes_stars() {
        assert_eq!(mask_user_id(Some("1234")), Some("***".to_string()));
        assert_eq!(mask_user_id(Some("")), Some("***".to_string()));
    }

    #[test]
    fn user_id_none_passthrough() {
        assert_eq!(mask_user_id(None), None);
    }

    #[test]
    fn user_id_multibyte_never_panics() {
        // 3 emoji = 12 bytes ≥ 5 — boundaries round conservatively.
        let out = mask_user_id(Some("🔑🔒🔑")).expect("masked");
        assert!(out.contains("..."), "shape preserved: {out}");
    }

    // ── mask_network_mask ────────────────────────────────────────────────

    #[test]
    fn network_mask_dual_stack_docs_value() {
        // Docs example (Данные API-ключа): IPv4/24 + IPv6/125, comma-separated.
        assert_eq!(
            mask_network_mask(Some("214.147.64.188/24,e6d8:e997:14e9:1a8e:f25a:6ce9:b4d2:d2c7/125")),
            Some("***/24,***/125".to_string())
        );
    }

    #[test]
    fn network_mask_single_and_open() {
        assert_eq!(mask_network_mask(Some("0.0.0.0/0")), Some("***/0".to_string()));
        assert_eq!(mask_network_mask(Some("10.0.0.5/32")), Some("***/32".to_string()));
    }

    #[test]
    fn network_mask_without_prefix_and_empty() {
        assert_eq!(mask_network_mask(Some("203.0.113.7")), Some("***".to_string()));
        assert_eq!(mask_network_mask(Some("")), Some(String::new()));
        assert_eq!(mask_network_mask(None), None);
    }

    // ── trait impls + flag independence ──────────────────────────────────

    /// Serializes the tests below: they all touch the module-global
    /// `AtomicBool` override, and without serialization a sibling test can
    /// flip the flag between another's set-and-assert window (observed as
    /// order-dependent failures). Strategy tests above are pure and untouched.
    static OVERRIDE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn account() -> AccountInfo {
        AccountInfo {
            uid: "IDC1A5EE71E98EBC".to_string(),
            email: "bailey@casper-rodriguez.co".to_string(),
            nickname: Some("Fernande".to_string()),
            balances: vec![],
            trading_permitted: true,
            withdrawals_permitted: true,
            p2p_permitted: false,
            coin_withdrawals_permitted: None,
            fiat_withdrawals_permitted: None,
            masking_note: None,
        }
    }

    #[test]
    fn account_info_mask_pii_when_enabled() {
        let _guard = OVERRIDE_LOCK.lock().expect("override lock");
        _test_set_pii_enabled(true);
        let mut a = account();
        a.mask_pii();
        assert_eq!(a.email, "b***@***.co");
        assert_eq!(a.nickname.as_deref(), Some("F***"));
        // uid stays operational (deliberate — see module docs).
        assert_eq!(a.uid, "IDC1A5EE71E98EBC");
    }

    #[test]
    fn account_info_noop_when_disabled() {
        let _guard = OVERRIDE_LOCK.lock().expect("override lock");
        _test_set_pii_enabled(false);
        let mut a = account();
        a.mask_pii();
        assert_eq!(a.email, "bailey@casper-rodriguez.co");
        assert_eq!(a.nickname.as_deref(), Some("Fernande"));
    }

    #[test]
    fn api_key_info_masks_name_and_network_mask() {
        let _guard = OVERRIDE_LOCK.lock().expect("override lock");
        _test_set_pii_enabled(true);
        let mut k = ApiKeyInfo {
            uid: "2b498c-287aee-b18ca4-04681a-a941b4".to_string(),
            name: "Lotlux-Namfix-8274".to_string(),
            network_mask: "214.147.64.188/24,e6d8::d2c7/125".to_string(),
            trading_permitted: true,
            withdrawals_permitted: true,
            p2p_permitted: false,
            masking_note: None,
        };
        k.mask_pii();
        assert_eq!(k.name, "L***");
        assert_eq!(k.network_mask, "***/24,***/125");
    }

    fn bare_code() -> TokenSpotCode {
        TokenSpotCode {
            id: "X".to_string(),
            code: "CODE".to_string(),
            client_id: None,
            currency: "usd".to_string(),
            amount: "1.0".to_string(),
            used: false,
            fee: None,
            created_at: "2026-01-01T00:00:00Z".to_string(),
            used_at: None,
            masking_note: None,
        }
    }

    #[test]
    fn code_masks_client_id_and_preserves_none() {
        let _guard = OVERRIDE_LOCK.lock().expect("override lock");
        _test_set_pii_enabled(true);
        let mut c = bare_code();
        c.client_id = Some("63778697127".to_string());
        c.mask_pii();
        assert_eq!(c.client_id.as_deref(), Some("63...27"));
        // `code` is NOT touched here — governed by EXCHANGE_MASK_ADDRESSES.
        assert_eq!(c.code, "CODE");

        let mut bare = bare_code();
        bare.mask_pii();
        assert_eq!(bare.client_id, None);
    }

    #[test]
    fn code_vec_masks_all_elements() {
        let _guard = OVERRIDE_LOCK.lock().expect("override lock");
        _test_set_pii_enabled(true);
        let mut a = bare_code();
        a.client_id = Some("67577999427".to_string());
        let mut b = bare_code();
        b.client_id = Some("39077212174".to_string());
        let mut codes = vec![a, b];
        codes.mask_pii();
        assert_eq!(codes[0].client_id.as_deref(), Some("67...27"));
        assert_eq!(codes[1].client_id.as_deref(), Some("39...74"));
    }

    #[test]
    fn pii_flag_is_independent_of_address_flag() {
        let _guard = OVERRIDE_LOCK.lock().expect("override lock");
        // Disabling PII masking must not disable address masking and vice
        // versa — the two flags cover different sensitivity classes.
        _test_set_pii_enabled(false);
        super::super::address_masker::_test_set_masking_enabled(true);
        assert!(!pii_masking_enabled());
        assert!(super::super::address_masker::masking_enabled());
        _test_set_pii_enabled(true);
        super::super::address_masker::_test_set_masking_enabled(false);
        assert!(pii_masking_enabled());
        assert!(!super::super::address_masker::masking_enabled());
        // Restore secure defaults for any test that runs after this one.
        _test_set_pii_enabled(true);
        super::super::address_masker::_test_set_masking_enabled(true);
    }

    #[test]
    fn pii_masking_note_tracks_the_flag() {
        let _guard = OVERRIDE_LOCK.lock().expect("override lock");
        _test_set_pii_enabled(true);
        let note = pii_masking_note("Identity fields are masked.");
        assert!(
            note.as_deref().is_some_and(|n| n.contains("EXCHANGE_MASK_PII=false")),
            "note must name the restart-time opt-out: {note:?}"
        );
        _test_set_pii_enabled(false);
        assert_eq!(pii_masking_note("x"), None, "no disclosure when PII masking is off");
        // Restore the secure default.
        _test_set_pii_enabled(true);
    }
}
