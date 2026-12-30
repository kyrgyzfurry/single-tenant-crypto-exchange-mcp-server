use std::borrow::Cow;
use std::fmt;
use std::str::FromStr;

use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive as _;
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};

/// Valid kline period values (in minutes). Referenced for parameter documentation.
/// (Pub-exported: `dead_code` doesn't fire for public API items.)
pub const KLINE_PERIODS: [i64; 12] = [1, 5, 15, 30, 60, 120, 240, 360, 720, 1440, 4320, 10080];

// ============================================================
// DecimalString — string-wrapped decimal for API compatibility
// ============================================================

/// A string-wrapped decimal value for API compatibility.
/// Serializes as string but supports exact decimal arithmetic.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct DecimalString(pub String);

impl DecimalString {
    /// Parse the string into a Decimal for arithmetic.
    pub fn to_decimal(&self) -> Result<Decimal, rust_decimal::Error> {
        Decimal::from_str(&self.0)
    }

    /// Create from a Decimal value.
    pub fn from_decimal(d: Decimal) -> Self {
        Self(d.to_string())
    }
}

impl fmt::Display for DecimalString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl From<&str> for DecimalString {
    fn from(s: &str) -> Self {
        Self(s.to_string())
    }
}

/// A decimal value deserialized from a JSON number **or numeric string**
/// (used by kline and similar API responses; the live API has documented
/// number↔string drift).
///
/// - JSON integers → exact `Decimal::from(i64/u64)`
/// - JSON floats → routed through `serde_json::Number::to_string()` (ryu
///   shortest representation), preserving the exact decimal digits as
///   written and avoiding f64→Decimal double-conversion loss
/// - JSON strings → trimmed, parsed with `Decimal::from_str`
///
/// Serializes as a JSON string for exact round-trip.
#[derive(Debug, Clone, PartialEq)]
pub struct DecimalNumber(pub Decimal);

impl JsonSchema for DecimalNumber {
    fn schema_name() -> Cow<'static, str> {
        "DecimalNumber".into()
    }

    fn schema_id() -> Cow<'static, str> {
        concat!(module_path!(), "::DecimalNumber").into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "description": "Exact decimal value serialized as string to avoid IEEE 754 f64 precision loss. Clients should cast this string to a decimal type for arithmetic (e.g., BigDecimal, Decimal).",
            "pattern": r"^-?[0-9]+(\.[0-9]+)?(E-?[0-9]+)?$"
        })
    }
}

impl DecimalNumber {
    /// Access the inner `Decimal` value.
    pub fn to_decimal(&self) -> Decimal {
        self.0
    }
}

impl<'de> Deserialize<'de> for DecimalNumber {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl serde::de::Visitor<'_> for V {
            type Value = DecimalNumber;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a JSON number or a numeric string")
            }

            fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<Self::Value, E> {
                Ok(DecimalNumber(Decimal::from(v)))
            }

            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Self::Value, E> {
                Ok(DecimalNumber(Decimal::from(v)))
            }

            /// Floats keep the historical exactness strategy: route through
            /// `serde_json::Number::to_string()` (ryu shortest representation),
            /// so `63000.0` → `"63000.0"` → exact Decimal — never a lossy
            /// `Decimal::from_f64` conversion.
            fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<Self::Value, E> {
                // from_f64 returns None for NaN/∞ — reject those; finite floats
                // stringify via ryu shortest representation (exact digits).
                let num =
                    serde_json::Number::from_f64(v).ok_or_else(|| E::custom(format!("invalid decimal number: {v}")))?;
                let s = num.to_string();
                Decimal::from_str(&s)
                    .map(DecimalNumber)
                    .map_err(|_| E::custom(format!("invalid decimal number: {s}")))
            }

            /// Numeric strings: the live API sometimes wraps
            /// decimals in strings; trim and parse exactly.
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Decimal::from_str(v.trim())
                    .map(DecimalNumber)
                    .map_err(|_| E::custom(format!("invalid decimal number: {v}")))
            }
        }
        deserializer.deserialize_any(V)
    }
}

impl Serialize for DecimalNumber {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        // Serialize as a string to preserve exact decimal representation.
        serializer.serialize_str(&self.0.to_string())
    }
}

impl fmt::Display for DecimalNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Lenient ID deserializer: accepts a JSON integer **or** a
/// string — first as decimal, then as bare hex. The TokenSpot docs show IDs
/// as numbers while the live API returns hex strings
/// (e.g. `"0123456789ABCD"` — synthetic); either shape must deserialize.
///
/// Ambiguity note: a string like `"abc"` parses as hex — acceptable for IDs,
/// since any parseable value is still a round-trippable identifier.
pub fn id_from_number_or_string<'de, D: serde::Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
    struct V;
    impl serde::de::Visitor<'_> for V {
        type Value = i64;

        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("an integer or an ID string (decimal or hex)")
        }

        fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<i64, E> {
            Ok(v)
        }

        fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<i64, E> {
            i64::try_from(v).map_err(|_| E::custom("id out of range"))
        }

        fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<i64, E> {
            let s = v.trim();
            if let Ok(n) = s.parse::<i64>() {
                return Ok(n);
            }
            i64::from_str_radix(s, 16).map_err(|_| E::custom(format!("non-numeric id: {v}")))
        }
    }
    d.deserialize_any(V)
}

/// Opaque TokenSpot identifier, passed through as a string.
///
/// The live wire form is a hex string on the GET endpoints (e.g.
/// `"DEADBEEF000001"` — synthetic example); the API docs describe numbers. Ids are *opaque*:
/// this helper keeps strings verbatim (hex stays hex, casing preserved)
/// and stringifies numeric inputs — no base conversion at all. The values
/// exceed f64's 2^53 exactness, so string form also makes corruption by
/// float-based JSON consumers impossible (live observation:
/// 16 of 17 corrupted). See README → "Large IDs are strings".
pub fn id_string_from_number_or_string<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    struct V;
    impl serde::de::Visitor<'_> for V {
        type Value = String;
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("an identifier string or number")
        }
        fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<String, E> {
            Ok(v.to_string())
        }
        fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<String, E> {
            Ok(v.to_string())
        }
        fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<String, E> {
            Ok(v.to_string())
        }
    }
    d.deserialize_any(V)
}

/// Lenient **count** deserializer: the live API returns
/// `Order.trades_count` as a decimal string like `"1.0"` while the docs
/// show a number. Parses either shape and rounds to `i64`.
pub fn count_from_number_or_string<'de, D: serde::Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
    struct V;
    impl serde::de::Visitor<'_> for V {
        type Value = i64;

        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("an integer or a decimal-string count (e.g. \"1.0\")")
        }

        fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<i64, E> {
            Ok(v)
        }

        fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<i64, E> {
            i64::try_from(v).map_err(|_| E::custom("count out of range"))
        }

        fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<i64, E> {
            let num = serde_json::Number::from_f64(v).ok_or_else(|| E::custom(format!("invalid count: {v}")))?;
            Decimal::from_str(&num.to_string())
                .ok()
                .and_then(|d| d.round().to_i64())
                .ok_or_else(|| E::custom(format!("invalid count: {v}")))
        }

        fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<i64, E> {
            Decimal::from_str(v.trim())
                .ok()
                .and_then(|d| d.round().to_i64())
                .ok_or_else(|| E::custom(format!("invalid count: {v}")))
        }
    }
    d.deserialize_any(V)
}

/// Lenient optional-string deserializer for fields the docs
/// type as `string|null` but the live API returns as a **number**
/// (`Deposit.confirmations`, `Deposit.block_number`, `Withdrawal.block_number`).
/// Accepts `null`, a string (as-is), or any JSON number (stringified).
pub fn opt_string_from_number_or_string<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    struct V;
    impl serde::de::Visitor<'_> for V {
        type Value = Option<String>;

        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("a string, a number, or null")
        }

        fn visit_none<E: serde::de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Self::Value, E> {
            Ok(Some(v.to_string()))
        }

        fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<Self::Value, E> {
            Ok(Some(v.to_string()))
        }

        fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Self::Value, E> {
            Ok(Some(v.to_string()))
        }

        fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<Self::Value, E> {
            let s = serde_json::Number::from_f64(v)
                .map(|n| n.to_string())
                .unwrap_or_else(|| v.to_string());
            Ok(Some(s))
        }
    }
    // `deserialize_any`, not `deserialize_option`: serde's default
    // `visit_some` errors with "invalid type: Option value" when the field
    // is present. JSON null reaches `visit_unit` here, which is handled.
    d.deserialize_any(V)
}
