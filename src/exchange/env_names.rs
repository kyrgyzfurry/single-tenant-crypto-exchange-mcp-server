//! The dialect's environment-variable names. Every `std::env::var` read AND every
//! user-facing message that names a flag goes through these, so a rename cannot
//! leave a read site, a disclosure note, or an error message behind.
//!
//! Each variable also carries its earlier `TOKENSPOT_*` name as a LEGACY ALIAS: a
//! redeployed server keeps working with an UNCHANGED MCP client config. Aliases are
//! deprecated — a notice is logged when one takes effect — and removed in 2.0.0.
//! The credential names match the exchange UI's own labels (API UID, API Key Secret);
//! the UID alone carries two legacy names because earlier releases used both.

use std::env::VarError;
use std::fmt;

/// One environment variable with a renamed-primary / legacy-alias list.
///
/// `Display` renders the PRIMARY name, so every disclosure, hint and error message
/// that interpolates a constant names the current variable — never an alias.
pub(crate) struct CompatEnv {
    /// The current name. PRESENT means present: an empty value is honored, never
    /// treated as "unset, fall back" — the fail-loud `VAR=` rules survive the rename.
    pub primary: &'static str,
    /// The legacy name(s) — accepted, deprecated, removed in 2.0.0. Consulted in
    /// order, only when the primary is absent; most variables carry exactly one.
    pub legacy: &'static [&'static str],
}

impl fmt::Display for CompatEnv {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.primary)
    }
}

/// The signing UID — the exchange UI's "API UID": sent in the TS-API-API-KEY header,
/// part of the HMAC payload, and the `uid` query parameter. There is no separate
/// "API key" value; earlier releases called this same value TOKENSPOT_API_KEY before the
/// clearer TOKENSPOT_API_KEY_UID name arrived, so both stay accepted as ordered aliases.
pub(crate) const API_UID: CompatEnv = CompatEnv {
    primary: "EXCHANGE_API_UID",
    legacy: &["TOKENSPOT_API_KEY_UID", "TOKENSPOT_API_KEY"],
};
/// The HMAC key — the exchange UI's "API Key Secret" (subject to the ≥32-byte house
/// entropy floor, enforced where the signature is built).
pub(crate) const API_KEY_SECRET: CompatEnv = CompatEnv {
    primary: "EXCHANGE_API_KEY_SECRET",
    legacy: &["TOKENSPOT_API_SECRET"],
};
pub(crate) const BASE_URL: CompatEnv = CompatEnv {
    primary: "EXCHANGE_BASE_URL",
    legacy: &["TOKENSPOT_BASE_URL"],
};
pub(crate) const RECV_WINDOW: CompatEnv = CompatEnv {
    primary: "EXCHANGE_RECV_WINDOW",
    legacy: &["TOKENSPOT_RECV_WINDOW"],
};
pub(crate) const MAX_RETRIES: CompatEnv = CompatEnv {
    primary: "EXCHANGE_MAX_RETRIES",
    legacy: &["TOKENSPOT_MAX_RETRIES"],
};
pub(crate) const MASK_ADDRESSES: CompatEnv = CompatEnv {
    primary: "EXCHANGE_MASK_ADDRESSES",
    legacy: &["TOKENSPOT_MASK_ADDRESSES"],
};
pub(crate) const MASK_CODES: CompatEnv = CompatEnv {
    primary: "EXCHANGE_MASK_CODES",
    legacy: &["TOKENSPOT_MASK_CODES"],
};
pub(crate) const MASK_PII: CompatEnv = CompatEnv {
    primary: "EXCHANGE_MASK_PII",
    legacy: &["TOKENSPOT_MASK_PII"],
};
pub(crate) const ALLOW_BURN_ADDRESS: CompatEnv = CompatEnv {
    primary: "EXCHANGE_ALLOW_BURN_ADDRESS",
    legacy: &["TOKENSPOT_ALLOW_BURN_ADDRESS"],
};
pub(crate) const VALIDATE_ADDRESSES: CompatEnv = CompatEnv {
    primary: "EXCHANGE_VALIDATE_ADDRESSES",
    legacy: &["TOKENSPOT_VALIDATE_ADDRESSES"],
};
pub(crate) const WS_URL: CompatEnv = CompatEnv {
    primary: "EXCHANGE_WS_URL",
    legacy: &["TOKENSPOT_WS_URL"],
};
pub(crate) const WS_STREAMS: CompatEnv = CompatEnv {
    primary: "EXCHANGE_WS_STREAMS",
    legacy: &["TOKENSPOT_WS_STREAMS"],
};
// HTTP-transport-only names: every read site lives behind `transport-http`, so the
// consts carry the same gate (the per-item style transport.rs uses) — otherwise the
// default stdio-only build flags them as never used.
#[cfg(feature = "transport-http")]
pub(crate) const HTTP_TOKEN: CompatEnv = CompatEnv {
    primary: "EXCHANGE_HTTP_TOKEN",
    legacy: &["TOKENSPOT_HTTP_TOKEN"],
};
#[cfg(feature = "transport-http")]
pub(crate) const HTTP_MAX_CONNECTIONS: CompatEnv = CompatEnv {
    primary: "EXCHANGE_HTTP_MAX_CONNECTIONS",
    legacy: &["TOKENSPOT_HTTP_MAX_CONNECTIONS"],
};
#[cfg(feature = "transport-http")]
pub(crate) const ALLOWED_ORIGINS: CompatEnv = CompatEnv {
    primary: "EXCHANGE_ALLOWED_ORIGINS",
    legacy: &["TOKENSPOT_ALLOWED_ORIGINS"],
};

/// Which name supplied a value — the outcome of the compatibility resolution.
#[derive(Debug, PartialEq)]
enum Sourced {
    Primary(String),
    /// The alias that took effect, named so the deprecation notice can say which.
    Legacy {
        value: String,
        name: &'static str,
    },
}

/// The pure resolution behind [`CompatEnv::get`], parameterized over the reader so
/// the contract is unit-tested without touching the process environment (the house
/// env-var testing rule). The primary wins whenever it is PRESENT — even empty — so
/// the fail-loud `VAR=` rules survive the rename; the legacy aliases are consulted
/// in order, only when the primary is absent. Any other error (not-Unicode)
/// propagates untouched.
fn resolve(read: impl Fn(&'static str) -> Result<String, VarError>, var: &CompatEnv) -> Result<Sourced, VarError> {
    match read(var.primary) {
        Err(VarError::NotPresent) => {}
        other => return other.map(Sourced::Primary),
    }
    for &name in var.legacy {
        match read(name) {
            Ok(value) => return Ok(Sourced::Legacy { value, name }),
            Err(VarError::NotPresent) => continue,
            Err(e) => return Err(e),
        }
    }
    Err(VarError::NotPresent)
}

impl CompatEnv {
    /// Read with the compatibility contract. The error type is unchanged, so every
    /// call site keeps its existing `.ok()` / `unwrap_or_else` handling. A legacy
    /// alias that takes effect logs a transport-aware deprecation notice naming it
    /// — once per variable, because every read site is once-at-construction or cached.
    pub(crate) fn get(&self) -> Result<String, VarError> {
        match resolve(std::env::var, self) {
            Ok(Sourced::Primary(v)) => Ok(v),
            Ok(Sourced::Legacy { value, name }) => {
                crate::bootstrap::logging::deprecation_notice(name, self.primary);
                Ok(value)
            }
            Err(e) => Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CompatEnv, Sourced, resolve};
    use std::env::VarError;

    const PROBE: CompatEnv = CompatEnv {
        primary: "EXCHANGE_PROBE",
        legacy: &["TOKENSPOT_PROBE"],
    };

    /// A reader over a fixed table — the pure resolution is tested through the REAL
    /// code path, never through the process environment.
    fn reader(table: &'static [(&'static str, &'static str)]) -> impl Fn(&'static str) -> Result<String, VarError> {
        move |name| match table.iter().find(|(n, _)| *n == name) {
            Some((_, v)) => Ok((*v).to_string()),
            None => Err(VarError::NotPresent),
        }
    }

    #[test]
    fn both_present_primary_wins() {
        let r = reader(&[("EXCHANGE_PROBE", "new"), ("TOKENSPOT_PROBE", "old")]);
        assert_eq!(resolve(r, &PROBE), Ok(Sourced::Primary("new".into())));
    }

    #[test]
    fn primary_only_is_used() {
        let r = reader(&[("EXCHANGE_PROBE", "new")]);
        assert_eq!(resolve(r, &PROBE), Ok(Sourced::Primary("new".into())));
    }

    #[test]
    fn legacy_only_is_the_fallback() {
        let r = reader(&[("TOKENSPOT_PROBE", "old")]);
        assert_eq!(
            resolve(r, &PROBE),
            Ok(Sourced::Legacy {
                value: "old".into(),
                name: "TOKENSPOT_PROBE"
            })
        );
    }

    #[test]
    fn neither_present_is_none() {
        let r = reader(&[]);
        assert_eq!(resolve(r, &PROBE), Err(VarError::NotPresent));
    }

    /// The fail-loud rule survives the rename: an EMPTY primary is honored, never
    /// treated as "unset, fall back" — otherwise `EXCHANGE_ALLOWED_ORIGINS=` (a
    /// startup error by design) would silently resurrect a legacy value.
    #[test]
    fn empty_primary_is_honored_not_treated_as_absent() {
        let r = reader(&[("EXCHANGE_PROBE", ""), ("TOKENSPOT_PROBE", "old")]);
        assert_eq!(resolve(r, &PROBE), Ok(Sourced::Primary(String::new())));
    }

    // ── the UID's dual legacy: the alias list is an ordered preference ──────

    const PROBE_TWO_LEGACIES: CompatEnv = CompatEnv {
        primary: "EXCHANGE_PROBE",
        legacy: &["TOKENSPOT_PROBE", "TOKENSPOT_OLD_PROBE"],
    };

    /// When several legacy names are set, the FIRST listed wins — a deployed config
    /// carrying both gets the name the docs recommended most recently.
    #[test]
    fn legacy_aliases_are_consulted_in_order() {
        let r = reader(&[("TOKENSPOT_PROBE", "newer"), ("TOKENSPOT_OLD_PROBE", "older")]);
        assert_eq!(
            resolve(r, &PROBE_TWO_LEGACIES),
            Ok(Sourced::Legacy {
                value: "newer".into(),
                name: "TOKENSPOT_PROBE"
            })
        );
    }

    /// A later alias is the last resort — and the deprecation notice must name the
    /// alias that actually took effect, never the first in the list.
    #[test]
    fn later_legacy_alias_is_the_last_resort_and_is_named() {
        let r = reader(&[("TOKENSPOT_OLD_PROBE", "older")]);
        assert_eq!(
            resolve(r, &PROBE_TWO_LEGACIES),
            Ok(Sourced::Legacy {
                value: "older".into(),
                name: "TOKENSPOT_OLD_PROBE"
            })
        );
    }
}
