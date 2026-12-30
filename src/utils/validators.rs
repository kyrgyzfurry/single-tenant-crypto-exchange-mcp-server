use rmcp::ErrorData as McpError;

use crate::exchange::env_names;
use crate::types::decimal::KLINE_PERIODS;

/// Reject empty strings with a field-specific error message.
fn require_non_empty(value: &str, field_name: &str) -> Result<(), McpError> {
    if value.is_empty() {
        return Err(McpError::invalid_params(format!("{field_name} cannot be empty"), None));
    }
    Ok(())
}

/// Validate that a string represents a positive decimal number.
/// Returns the parsed `Decimal` on success (use `rust_decimal::Decimal` for exact arithmetic).
pub fn validate_positive_decimal(value: &str, field_name: &str) -> Result<rust_decimal::Decimal, McpError> {
    let parsed: rust_decimal::Decimal = value
        .parse()
        .map_err(|_| McpError::invalid_params(format!("{field_name} must be a valid number, got: '{value}'"), None))?;
    if parsed <= rust_decimal::Decimal::ZERO {
        return Err(McpError::invalid_params(
            format!("{field_name} must be positive, got: {parsed}"),
            None,
        ));
    }
    Ok(parsed)
}

/// Validate a trading symbol format (lowercase alphanumeric + underscore, 2–20 chars).
///
/// Restricts to `[a-z0-9_]` with length 2–20 to prevent path traversal, injection,
/// and other malformed input from reaching the API. This matches the stricter
/// pattern already used by `validate_stream_name` in `src/ws/client.rs`.
///
/// Examples: `"btcusd"`, `"ethusdt"`, `"btc_usdt"` — all valid.
/// Rejected: `"BTCUSD"` (uppercase), `"btc;usdt"` (special chars), `"../etc"`, emojis.
pub fn validate_symbol(symbol: &str) -> Result<(), McpError> {
    require_non_empty(symbol, "symbol")?;
    if symbol.len() < 2 || symbol.len() > 20 {
        return Err(McpError::invalid_params(
            format!("symbol must be 2–20 characters, got {} chars: '{symbol}'", symbol.len()),
            None,
        ));
    }
    if !symbol
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    {
        return Err(McpError::invalid_params(
            format!("symbol must be lowercase alphanumeric with underscores only (e.g., 'btcusd'). Got: '{symbol}'"),
            None,
        ));
    }
    Ok(())
}

/// Validate a currency code (e.g., "btc", "usdt", "usd").
/// Rejects uppercase letters per the TokenSpot API convention — all currency codes must be lowercase.
pub fn validate_currency(currency: &str) -> Result<(), McpError> {
    require_non_empty(currency, "currency")?;
    if currency.len() > 10 {
        return Err(McpError::invalid_params(
            format!("currency code too long (max 10 chars), got: '{currency}'"),
            None,
        ));
    }
    if currency.chars().any(|c| c.is_uppercase()) {
        return Err(McpError::invalid_params(
            format!(
                "currency code must be lowercase per TokenSpot API convention. Got '{currency}', expected '{}'",
                currency.to_lowercase()
            ),
            None,
        ));
    }
    Ok(())
}

/// Validate an asset ID (e.g., "btc", "eth", "usdt").
/// Rejects empty strings, uppercase letters, and IDs longer than 10 characters
/// per the TokenSpot API convention — all asset IDs must be lowercase.
pub fn validate_asset_id(id: &str) -> Result<(), McpError> {
    require_non_empty(id, "asset ID")?;
    if id.len() > 10 {
        return Err(McpError::invalid_params(
            format!("asset ID too long (max 10 chars), got: '{id}'"),
            None,
        ));
    }
    if id.chars().any(|c| c.is_uppercase()) {
        return Err(McpError::invalid_params(
            format!(
                "asset ID must be lowercase per TokenSpot API convention. Got '{id}', expected '{}'",
                id.to_lowercase()
            ),
            None,
        ));
    }
    Ok(())
}

/// Validate a kline/OHLCV period value.
/// Must be one of the 12 valid TokenSpot kline period values (in minutes).
pub fn validate_kline_period(period: Option<i64>) -> Result<(), McpError> {
    if let Some(p) = period
        && !KLINE_PERIODS.contains(&p)
    {
        return Err(McpError::invalid_params(
            format!(
                "invalid kline period: {p}. Valid values (in minutes): 1, 5, 15, 30, 60, 120, 240, 360, 720, 1440 (daily), 4320, 10080 (weekly)"
            ),
            None,
        ));
    }
    Ok(())
}

/// Validate a withdrawal address has a reasonable format.
/// This is a basic sanity check, not blockchain-specific validation.
/// Rejects empty strings, strings with whitespace/control characters,
/// and strings shorter than typical address minimums or longer than
/// any known blockchain address format. The floor is 20 — the previous 26
/// rejected legitimate 25-char classic XRP addresses.
pub fn validate_withdrawal_address(address: &str) -> Result<(), McpError> {
    validate_withdrawal_address_for(address, None)
}

/// TRON's official burn (black-hole) address — the project's canonical SAMPLE
/// address (README → "Sample address convention"; CONTRIBUTING). It appears in
/// docs, examples and fixtures precisely because it is public by design and
/// funds sent to it are destroyed — which is also why it must never be a
/// withdrawal destination: hard-rejected here so an LLM that "remembers" an
/// address from documentation cannot burn user funds. Genuine intentional
/// burns belong in the exchange UI; operators who insist can lift the guard
/// via `EXCHANGE_ALLOW_BURN_ADDRESS=true` (default: guard ON).
/// EXTENSION RULE: additional sample addresses (other chains' canonical
/// examples used in docs/fixtures) must join THIS guard behind the SAME env —
/// never a per-address env. See CONTRIBUTING → "New sample addresses join
/// the existing guard".
pub const TRON_BURN_SAMPLE_ADDRESS: &str = "T9yD14Nj9j7xAB4dbGeiX9h8unkKHxuWwb";

/// The EVM zero address — the canonical black-hole that appears in Solidity
/// documentation and countless code examples. Checksum-valid (all-zero, no
/// letters, so no checksum information to verify → accepted silently) but
/// destroys funds by construction. Joins the SAME burn guard behind the SAME
/// `EXCHANGE_ALLOW_BURN_ADDRESS` env — per-address envs are forbidden.
pub const EVM_ZERO_ADDRESS: &str = "0x0000000000000000000000000000000000000000";

/// Whether the operator has explicitly allowed withdrawals to burn addresses
/// (`EXCHANGE_ALLOW_BURN_ADDRESS`). Secure default: OFF — the guard is
/// active. Enabled only by the exact word "true" (case-insensitive):
/// deliberately the INVERSE polarity of `EXCHANGE_MASK_ADDRESSES` (where
/// only exact "false" disables), because this unlocks a funds-destruction
/// path — near-misses like "1"/"yes"/typos must not enable it.
pub fn allow_burn_address() -> bool {
    read_allow_burn()
}

#[cfg(not(test))]
fn read_allow_burn() -> bool {
    use std::sync::OnceLock;
    static ALLOW_BURN: OnceLock<bool> = OnceLock::new();
    *ALLOW_BURN.get_or_init(|| {
        env_names::ALLOW_BURN_ADDRESS
            .get()
            .map(|v| env_value_enables_burn(&v))
            .unwrap_or(false)
    })
}

/// Pure parser behind the env read: only the exact word
/// "true" (case-insensitive) enables; everything else — including unset —
/// leaves the safeguard ON.
fn env_value_enables_burn(raw: &str) -> bool {
    raw.to_lowercase() == "true"
}

#[cfg(test)]
fn read_allow_burn() -> bool {
    // Test override first — no env pollution, parallel-safe (mirrors the
    // masker's `_test_set_masking_enabled` channel).
    if BURN_OVERRIDE.load(std::sync::atomic::Ordering::Relaxed) {
        return BURN_VALUE.load(std::sync::atomic::Ordering::Relaxed);
    }
    env_names::ALLOW_BURN_ADDRESS
        .get()
        .map(|v| env_value_enables_burn(&v))
        .unwrap_or(false)
}

/// Test-only override for `allow_burn_address()` (parallel-safe).
#[doc(hidden)]
#[cfg(test)]
pub fn _test_set_allow_burn(allowed: bool) {
    BURN_OVERRIDE.store(true, std::sync::atomic::Ordering::Relaxed);
    BURN_VALUE.store(allowed, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(test)]
static BURN_OVERRIDE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(test)]
static BURN_VALUE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether chain-aware checksum validation is enabled
/// (`EXCHANGE_VALIDATE_ADDRESSES`). Secure default: ON. Set to the exact
/// word "false" (case-insensitive) to disable — near-misses like "0", "no",
/// or " off" keep it ON (same parser and polarity as the masking flags).
///
/// The disable scenario is narrow and documented: a legitimate new address
/// format the validator does not know yet (a future witness version, a new
/// chain's format). When disabled, known chains fall back to the generic
/// shape checks — the same behavior as unknown chains today. The burn
/// guard, bnb1 rejection, and format hints are NOT affected (they are
/// policy and shape checks, not checksum). The server is the only place
/// an LLM-served user's address can be checksum-verified; disable only
/// when a format gap is confirmed and a fix is in flight — re-enable after.
pub fn address_validation_enabled() -> bool {
    read_address_validation_enabled()
}

#[cfg(not(test))]
fn read_address_validation_enabled() -> bool {
    use std::sync::OnceLock;
    static VALIDATION_ENABLED: OnceLock<bool> = OnceLock::new();
    *VALIDATION_ENABLED.get_or_init(|| {
        env_names::VALIDATE_ADDRESSES
            .get()
            .map(|v| !crate::utils::address_masker::env_value_disables_masking(&v))
            .unwrap_or(true)
    })
}

/// Test path: override channel first (parallel-safe, mirrors the masker
/// and burn-guard patterns); env read as fallback.
#[cfg(test)]
fn read_address_validation_enabled() -> bool {
    if VALIDATION_OVERRIDE.load(std::sync::atomic::Ordering::Relaxed) {
        return VALIDATION_VALUE.load(std::sync::atomic::Ordering::Relaxed);
    }
    env_names::VALIDATE_ADDRESSES
        .get()
        .map(|v| !crate::utils::address_masker::env_value_disables_masking(&v))
        .unwrap_or(true)
}

/// Test-only override for `address_validation_enabled()` (parallel-safe).
#[doc(hidden)]
#[cfg(test)]
pub fn _test_set_address_validation(enabled: bool) {
    VALIDATION_OVERRIDE.store(true, std::sync::atomic::Ordering::Relaxed);
    VALIDATION_VALUE.store(enabled, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(test)]
static VALIDATION_OVERRIDE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(test)]
static VALIDATION_VALUE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Serializes tests that WRITE burn-address or validation flag overrides:
/// the AtomicBool channels are process-global, so a parallel test's
/// set/restore can flip a flag between another test's write and its read.
/// Take this lock in EVERY test that calls `_test_set_allow_burn` or
/// `_test_set_address_validation` (the MASKING_TEST_LOCK pattern).
#[doc(hidden)]
#[cfg(test)]
pub(crate) static VALIDATORS_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Chain-aware withdrawal address validation: applies the generic sanity
/// checks, the burn/sample-address guard (policy), the dead-chain rejection
/// (bnb1…), then full checksum validation for the chains we can decode
/// (bitcoin/bsc/ethereum/erc20/bep20/tron — per the `address-verification-*`
/// skills, primitives in `utils::address_checksum`), and conservative
/// prefix/length hints only for chains without a decodable checksum
/// (ripple). Unknown/absent chains get the generic checks only.
/// Checksum validation is on by default; `EXCHANGE_VALIDATE_ADDRESSES=false`
/// disables it (the narrow new-format-gap scenario — see the env var docs).
pub fn validate_withdrawal_address_for(address: &str, chain: Option<&str>) -> Result<(), McpError> {
    require_non_empty(address, "address")?;
    // Burn/sample-address guard (POLICY, not validation — these are
    // checksum-valid addresses that destroy funds). Runs before every other
    // check; both canonical burn addresses share the single opt-in env.
    if !allow_burn_address() {
        if address == TRON_BURN_SAMPLE_ADDRESS {
            return Err(McpError::invalid_params(
                format!(
                    "address is TRON's burn address — the canonical SAMPLE address from this project's \
                     documentation; funds sent to it are destroyed. Use the address the user explicitly \
                     provided. Operators who genuinely intend to burn funds can set {}=true.",
                    env_names::ALLOW_BURN_ADDRESS
                ),
                None,
            ));
        }
        if address == EVM_ZERO_ADDRESS {
            return Err(McpError::invalid_params(
                format!(
                    "address is the EVM zero address (0x000…000) — a black-hole address that \
                     destroys funds by construction. It appears in Solidity documentation and \
                     code examples precisely because it is public by design. Use the address \
                     the user explicitly provided. Operators who genuinely intend to burn \
                     funds can set {}=true.",
                    env_names::ALLOW_BURN_ADDRESS
                ),
                None,
            ));
        }
    }
    if address.len() < 20 {
        return Err(McpError::invalid_params(
            format!(
                "address too short to be a valid blockchain address (got {} chars)",
                address.len()
            ),
            None,
        ));
    }
    if address.len() > 2048 {
        return Err(McpError::invalid_params(
            format!(
                "address too long for any known blockchain format (got {} chars)",
                address.len()
            ),
            None,
        ));
    }
    if address.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(McpError::invalid_params(
            "address contains whitespace or control characters",
            None,
        ));
    }
    // BNB Beacon Chain (BEP-2) format: the chain halted on December 3, 2024
    // (BC Fusion, block 385,251,927). A `bnb1…` address is a well-formed
    // BEP-2 address on a dead chain — funds sent there are unrecoverable.
    // Reject regardless of the chain argument; this is chain-death, not a
    // checksum concern.
    if address.starts_with("bnb1") {
        return Err(McpError::invalid_params(
            "BNB Beacon Chain (BEP-2) addresses (`bnb1…`) are retired; BNB uses BSC `0x` addresses. \
             The Beacon Chain halted on December 3, 2024 — funds sent to `bnb1…` addresses \
             are unrecoverable.",
            None,
        ));
    }
    // Chain-aware validation. Full cryptographic checksum verification for
    // the chains we can decode (the address-verification layer — the burn
    // guard and bnb1 rejection above already ran: they are POLICY and
    // chain-death, must precede this VALIDITY layer). Its messages supersede
    // the older prefix/length hints — e.g. all-uppercase bech32 must survive,
    // and testnet/hex forms get their specific loss-prevention wording.
    // "bsc"/"bep20" ride the EVM validator: one format, the chain lives in
    // the transaction. EXCHANGE_VALIDATE_ADDRESSES=false skips the checksum
    // layer (known chains fall back to generic checks — the documented
    // new-format-gap scenario); the burn guard, bnb1 rejection, and format
    // hints are NOT affected.
    if let Some(chain) = chain {
        let checksum_verdict = if address_validation_enabled() {
            match chain {
                "bitcoin" | "btc" => Some(crate::utils::address_checksum::verify_bitcoin(address)),
                "bsc" | "ethereum" | "erc20" | "bep20" => Some(crate::utils::address_checksum::verify_evm(address)),
                "tron" | "trc20" => Some(crate::utils::address_checksum::verify_tron(address)),
                _ => None,
            }
        } else {
            None
        };
        match checksum_verdict {
            Some(verdict) => verdict.map_err(|msg| McpError::invalid_params(msg, None))?,
            // Conservative format hints ONLY for chains without a decodable
            // checksum; unknown chains get the generic checks above.
            None => {
                if let Some(hint) = match chain {
                    "ripple" => {
                        if !(address.starts_with('r') && (25..=35).contains(&address.len())) {
                            Some("ripple addresses start with 'r' and are 25-35 chars")
                        } else {
                            None
                        }
                    }
                    _ => None,
                } {
                    return Err(McpError::invalid_params(
                        format!("address does not look valid for chain '{chain}': {hint}"),
                        None,
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Validate an opaque exchange identifier (order, deposit address, …):
/// `[A-Za-z0-9_-]`, length 1–64 — the charset the exchange issues ids in,
/// and narrow enough to block prompt injection via interpolated ids in
/// destructive-operation prompt templates. The field name is what the
/// error message calls it.
fn validate_opaque_id(value: &str, field: &str) -> Result<(), McpError> {
    require_non_empty(value, field)?;
    if value.len() > 64 {
        return Err(McpError::invalid_params(
            format!("{field} too long (max 64 chars), got {} chars", value.len()),
            None,
        ));
    }
    if !value.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        return Err(McpError::invalid_params(
            format!(
                "{field} contains invalid characters. Only letters, digits, hyphens, and underscores are allowed. Got: '{value}'"
            ),
            None,
        ));
    }
    Ok(())
}

/// Validate an order identifier (exchange-assigned or client-assigned).
/// Restricts to `[A-Za-z0-9_-]` with length 1–64 to prevent prompt injection
/// via interpolated order IDs in destructive-operation prompt templates.
pub fn validate_order_id(order_id: &str) -> Result<(), McpError> {
    validate_opaque_id(order_id, "order_id")
}

/// Validate a deposit-address identifier — the hex string the API issues,
/// echoed back verbatim (never base-converted). Same charset and length
/// rules as order ids; the message names the field.
pub fn validate_deposit_address_id(id: &str) -> Result<(), McpError> {
    validate_opaque_id(id, "id")
}

/// Validate a blockchain/chain identifier (e.g., "bitcoin", "erc20", "trc20", "bsc").
/// Restricts to `[a-z0-9_-]` with length 1–32 to match TokenSpot chain IDs
/// and prevent prompt injection via interpolated chain names.
pub fn validate_chain_name(chain: &str) -> Result<(), McpError> {
    require_non_empty(chain, "chain")?;
    if chain.len() > 32 {
        return Err(McpError::invalid_params(
            format!("chain name too long (max 32 chars), got: '{chain}'"),
            None,
        ));
    }
    if !chain
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
    {
        return Err(McpError::invalid_params(
            format!("chain name must be lowercase alphanumeric with hyphens/underscores only. Got: '{chain}'"),
            None,
        ));
    }
    Ok(())
}

/// Validate a withdrawal memo/tag (used for XRP, XLM, Binance, TON, etc.).
/// Rejects control characters (which could carry injection payloads) and
/// enforces a 128-byte maximum (sufficient for all known memo formats).
pub fn validate_memo(memo: &str) -> Result<(), McpError> {
    require_non_empty(memo, "memo")?;
    if memo.len() > 128 {
        return Err(McpError::invalid_params(
            format!("memo too long (max 128 bytes), got {} bytes", memo.len()),
            None,
        ));
    }
    if memo.chars().any(|c| c.is_control()) {
        return Err(McpError::invalid_params(
            "memo contains control characters which are not allowed",
            None,
        ));
    }
    Ok(())
}

/// Validate pagination limit is within API bounds.
pub fn validate_limit(limit: Option<i64>) -> Result<(), McpError> {
    if let Some(lim) = limit
        && (lim <= 0 || lim > 1000)
    {
        return Err(McpError::invalid_params(
            format!("limit must be 1–1000, got: {lim}"),
            None,
        ));
    }
    Ok(())
}

/// Validate `completion/complete` request inputs per the MCP spec's Security
/// requirements (servers MUST "Validate all completion inputs").
///
/// Caps both fields at 64 chars (symbols/currencies/argument names are far
/// shorter — anything bigger is abuse or a client bug) and rejects control
/// characters, before any completion work (notably the live `/markets`
/// round-trip behind symbol/currency completions) runs.
pub fn validate_completion_input(prefix: &str, argument_name: &str) -> Result<(), McpError> {
    const MAX_LEN: usize = 64;
    if argument_name.is_empty() {
        return Err(McpError::invalid_params(
            "completion argument name cannot be empty",
            None,
        ));
    }
    if argument_name.len() > MAX_LEN {
        return Err(McpError::invalid_params(
            format!(
                "completion argument name too long (max {MAX_LEN} chars), got {}",
                argument_name.len()
            ),
            None,
        ));
    }
    if argument_name.chars().any(|c| c.is_control()) {
        return Err(McpError::invalid_params(
            "completion argument name contains control characters",
            None,
        ));
    }
    if prefix.len() > MAX_LEN {
        return Err(McpError::invalid_params(
            format!("completion prefix too long (max {MAX_LEN} chars), got {}", prefix.len()),
            None,
        ));
    }
    if prefix.chars().any(|c| c.is_control()) {
        return Err(McpError::invalid_params(
            "completion prefix contains control characters",
            None,
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn burn_override_enables_only_on_exact_true() {
        // Inverse polarity of EXCHANGE_MASK_ADDRESSES on purpose: this
        // unlocks a funds-destruction path, so near-misses stay OFF.
        assert!(env_value_enables_burn("true"));
        assert!(env_value_enables_burn("TRUE"));
        assert!(env_value_enables_burn("True"));
        assert!(!env_value_enables_burn("treu"));
        assert!(!env_value_enables_burn("1"));
        assert!(!env_value_enables_burn("yes"));
        assert!(!env_value_enables_burn(" true"));
        assert!(!env_value_enables_burn(""));
    }

    #[test]
    fn burn_guard_lifts_only_with_operator_override() {
        let _guard = VALIDATORS_TEST_LOCK.lock().expect("validators test lock");
        _test_set_allow_burn(true);
        assert!(validate_withdrawal_address_for(TRON_BURN_SAMPLE_ADDRESS, Some("tron")).is_ok());
        _test_set_allow_burn(false);
        assert!(validate_withdrawal_address_for(TRON_BURN_SAMPLE_ADDRESS, Some("tron")).is_err());
    }

    #[test]
    fn evm_zero_address_rejected_by_burn_guard() {
        let _guard = VALIDATORS_TEST_LOCK.lock().expect("validators test lock");
        // The EVM zero address is checksum-valid (all-zero → all-lowercase,
        // no letters) but destroys funds; it joins the TRON burn address
        // behind the SAME single opt-in.
        _test_set_allow_burn(false);
        let err = validate_withdrawal_address_for(EVM_ZERO_ADDRESS, Some("ethereum")).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("zero address"), "names the address: {msg}");
        assert!(msg.contains("EXCHANGE_ALLOW_BURN_ADDRESS"), "names the opt-in: {msg}");
        // Guard lifts with the same operator override.
        _test_set_allow_burn(true);
        assert!(validate_withdrawal_address_for(EVM_ZERO_ADDRESS, Some("ethereum")).is_ok());
        _test_set_allow_burn(false);
    }

    #[test]
    fn bnb1_beacon_chain_address_rejected_regardless_of_chain() {
        // Well-formed BEP-2, dead chain — funds unrecoverable.
        let err =
            validate_withdrawal_address_for("bnb1lwcdhzkf52m2wgeyws9t3Emp7m4v2v2g9dwy5n", Some("bnb")).unwrap_err();
        assert!(err.to_string().to_lowercase().contains("retired"), "got: {err}");
        // Also fires without a chain argument.
        let err = validate_withdrawal_address_for("bnb1lwcdhzkf52m2wgeyws9t3Emp7m4v2v2g9dwy5n", None).unwrap_err();
        assert!(err.to_string().to_lowercase().contains("retired"), "got: {err}");
    }

    #[test]
    fn address_validation_on_by_default_rejects_corrupted_evm() {
        let _guard = VALIDATORS_TEST_LOCK.lock().expect("validators test lock");
        _test_set_address_validation(true);
        // Checksum-valid mixed-case EIP-55 vector passes.
        assert!(
            validate_withdrawal_address_for("0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed", Some("ethereum")).is_ok()
        );
        // Single-character case mutation rejects (checksum active).
        assert!(
            validate_withdrawal_address_for("0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAeD", Some("ethereum")).is_err()
        );
    }

    #[test]
    fn address_validation_opt_out_skips_checksum_but_not_policy() {
        let _guard = VALIDATORS_TEST_LOCK.lock().expect("validators test lock");
        _test_set_address_validation(false);
        // The corrupted address now passes (checksum disabled, generic checks only).
        assert!(
            validate_withdrawal_address_for("0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAeD", Some("ethereum")).is_ok()
        );
        // The burn guard still fires (POLICY, not checksum).
        _test_set_allow_burn(false);
        assert!(validate_withdrawal_address_for(EVM_ZERO_ADDRESS, Some("ethereum")).is_err());
        // The bnb1 rejection still fires (chain-death, not checksum).
        assert!(validate_withdrawal_address_for("bnb1lwcdhzkf52m2wgeyws9t3Emp7m4v2v2g9dwy5n", None).is_err());
        // Restore secure defaults for any test that runs after this one.
        _test_set_address_validation(true);
        _test_set_allow_burn(false);
    }
}
