//! The dialect's constants — the single source of truth for every exchange-specific
//! literal (REST paths, env-var names, URLs, auth headers, resource URIs, tool
//! names). Tool, prompt, resource, and client code references these instead of
//! inline literals, so one table change is one reviewed diff. Values here are wire
//! truth — fixture- and snapshot-pinned: never change a value without a drift-table
//! row and a fixture shaped by it (CONTRIBUTING → Upstream drift protocol).
//!
//! Nothing is parametrized at runtime: these are compile-time constants. Keep every
//! item `pub(crate)` — the cross-crate verification surface does not need them.

pub(crate) mod endpoints;
pub(crate) mod env_names;
pub(crate) mod headers;
pub(crate) mod resource_uris;
pub(crate) mod tool_names;
pub(crate) mod urls;

/// The only dialect this build speaks. Strict selector for the `EXCHANGE` env var —
/// the config-side boundary that later selects the exchange profile. Unset → default;
/// any other value (wrong case, empty, unknown) → startup error naming the valid
/// values. No silent fallback: a `VAR=` typo must fail loud, not default.
pub(crate) const DEFAULT_DIALECT: &str = "tokenspot";

pub(crate) fn resolve_dialect(raw: Option<&str>) -> Result<&'static str, String> {
    match raw.map(str::trim) {
        None => Ok(DEFAULT_DIALECT),
        Some(v) if v == DEFAULT_DIALECT => Ok(DEFAULT_DIALECT),
        Some(other) => Err(format!("Unknown EXCHANGE '{other}'. Valid values: {DEFAULT_DIALECT}.")),
    }
}

#[cfg(test)]
mod tests {
    use super::resolve_dialect;

    #[test]
    fn dialect_unset_defaults_to_tokenspot() {
        assert_eq!(resolve_dialect(None), Ok("tokenspot"));
    }

    #[test]
    fn dialect_exact_value_is_accepted() {
        assert_eq!(resolve_dialect(Some("tokenspot")), Ok("tokenspot"));
    }

    #[test]
    fn dialect_surrounding_whitespace_is_trimmed() {
        assert_eq!(
            resolve_dialect(Some("  tokenspot ")),
            Ok("tokenspot"),
            "env padding is not a typo"
        );
    }

    #[test]
    fn dialect_wrong_case_is_rejected() {
        let err = resolve_dialect(Some("Tokenspot")).expect_err("the dialect name is case-exact");
        assert!(err.contains("Valid values: tokenspot"), "names the valid values: {err}");
    }

    #[test]
    fn dialect_empty_is_rejected() {
        // An `EXCHANGE=` typo in a .env file must fail loud rather than silently default.
        let err = resolve_dialect(Some("")).expect_err("empty is not unset");
        assert!(err.contains("Unknown EXCHANGE"), "got: {err}");
    }

    #[test]
    fn dialect_unknown_names_valid_values() {
        let err = resolve_dialect(Some(" binance ")).expect_err("unknown dialect");
        assert!(err.contains("'binance'"), "echoes the rejected value: {err}");
        assert!(err.contains("tokenspot"), "names the valid values: {err}");
    }
}
