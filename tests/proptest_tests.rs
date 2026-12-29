// ============================================================
// Property-Based Testing
//
// Proptest tests that validate non-panicking behavior across
// arbitrary/malformed inputs for all public validators.
// ============================================================

use proptest::prelude::*;
use single_tenant_crypto_exchange_mcp_server::utils::*;

proptest! {
    /// validate_currency must never panic, regardless of input.
    #[test]
    fn validate_currency_never_panics(s in ".*") {
        let _ = validate_currency(&s);
    }

    /// validate_symbol must never panic, regardless of input.
    #[test]
    fn validate_symbol_never_panics(s in ".*") {
        let _ = validate_symbol(&s);
    }

    /// validate_asset_id must never panic, regardless of input.
    #[test]
    fn validate_asset_id_never_panics(s in ".*") {
        let _ = validate_asset_id(&s);
    }

    /// validate_positive_decimal must never panic, regardless of input.
    #[test]
    fn validate_positive_decimal_never_panics(s in ".*") {
        let _ = validate_positive_decimal(&s, "test_field");
    }

    /// Lowercase alphanumeric strings up to 10 chars must be accepted as currencies.
    #[test]
    fn validate_currency_lowercase_accepted(s in "[a-z0-9]{1,10}") {
        assert!(validate_currency(&s).is_ok(),
            "validate_currency should accept lowercase alphanumeric: '{s}'");
    }

    /// All-uppercase strings must be rejected as currencies.
    #[test]
    fn validate_currency_uppercase_rejected(s in "[A-Z]+") {
        assert!(validate_currency(&s).is_err(),
            "validate_currency should reject uppercase: '{s}'");
    }

    /// Positive decimal strings must be accepted.
    #[test]
    fn validate_positive_decimal_accepts_valid(
        (int_part, frac_part) in (1u64..1000000u64, 0u64..1000000u64)
    ) {
        let dec = if frac_part == 0 {
            format!("{int_part}")
        } else {
            format!("{int_part}.{frac_part}")
        };
        assert!(validate_positive_decimal(&dec, "test").is_ok(),
            "validate_positive_decimal should accept: '{dec}'");
    }

    /// The 12 valid kline period values must all be accepted.
    #[test]
    fn validate_kline_period_valid_values(period in prop_oneof![
        Just(1i64), Just(5), Just(15), Just(30), Just(60),
        Just(120), Just(240), Just(360), Just(720),
        Just(1440), Just(4320), Just(10080)
    ]) {
        assert!(validate_kline_period(Some(period)).is_ok(),
            "validate_kline_period should accept: {period}");
    }

    /// Chain-aware withdrawal-address validation must never panic across the
    /// checksum decode paths (base58check, bech32/bech32m, EIP-55) — arbitrary
    /// strings, one run per known chain plus the chain-less generic path.
    #[test]
    fn validate_withdrawal_address_for_never_panics(
        s in ".*",
        chain in proptest::option::of(prop_oneof![
            Just("bitcoin"), Just("btc"), Just("bsc"), Just("ethereum"),
            Just("erc20"), Just("tron"), Just("trc20"),
        ]),
    ) {
        let _ = validate_withdrawal_address_for(&s, chain);
    }
}
