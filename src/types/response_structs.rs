use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::decimal::{
    DecimalNumber, count_from_number_or_string, id_string_from_number_or_string, opt_string_from_number_or_string,
};
use super::enums::*;

// ============================================================
// Account
// ============================================================

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ApiKeyInfo {
    pub uid: String,
    pub name: String,
    pub network_mask: String,
    pub trading_permitted: bool,
    pub withdrawals_permitted: bool,
    pub p2p_permitted: bool,
    /// Output-only masking disclosure — see `DepositAddress::masking_note`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub masking_note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct AccountInfo {
    pub uid: String,
    pub email: String,
    pub nickname: Option<String>,
    pub balances: Vec<Balance>,
    pub trading_permitted: bool,
    pub withdrawals_permitted: bool,
    pub p2p_permitted: bool,
    /// Crypto (coin-rail) withdrawal permission. Documented at
    /// api-docs.tokenspot.com (field verified in the docs audit)
    /// but absent from older wire shapes — serde's unknown-field dropping
    /// meant it never surfaced until the docs re-read. Modeled as `Option<bool>` + `#[serde(default)]` because:
    /// (a) lenient where the exchange speaks — an absent field must not fail
    ///     the whole `/account/info` deserialization (house rule);
    /// (b) a plain `bool` with `#[serde(default)]` would silently report
    ///     `false` ("denied") for a permission the API simply didn't mention —
    ///     for a PERMISSION field that misreport is operationally dangerous;
    ///     `None` says "not reported by this API shape", which is the truth.
    #[serde(default)]
    pub coin_withdrawals_permitted: Option<bool>,
    /// Fiat-rail withdrawal permission — added in the same docs
    /// audit; same `Option<bool>` + `#[serde(default)]` rationale.
    #[serde(default)]
    pub fiat_withdrawals_permitted: Option<bool>,
    /// Output-only masking disclosure — see `DepositAddress::masking_note`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub masking_note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Balance {
    pub currency: String,
    pub balance: String,
    #[serde(default)]
    pub locked: String,
    #[serde(default)]
    pub order_locked: String,
    #[serde(default)]
    pub withdraw_locked: String,
    #[serde(default)]
    pub p2p_locked: String,
    #[serde(default)]
    pub credit_limit: String,
    #[serde(default)]
    pub available_to_withdraw: String,
    #[serde(default)]
    pub credit_usage_fee: String,
    #[serde(default)]
    pub credit_overdue_fee: String,
}

// ============================================================
// Assets
// ============================================================

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Asset {
    pub id: String,
    pub symbol: String,
    #[serde(default)]
    pub chains: Vec<Chain>,
    #[serde(rename = "type")]
    pub asset_type: AssetType,
    pub precision: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Chain {
    pub withdraw_fee: String,
    pub title: String,
    pub deposit_status: String,
    #[serde(default)]
    pub deposit_status_description: String,
    pub withdraw_status: String,
    #[serde(default)]
    pub withdraw_status_description: String,
    pub blockchain: String,
    pub min_deposit_amount: String,
    pub min_withdraw_amount: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Blockchain {
    pub key: String,
    pub explorer_transaction: String,
    pub explorer_address: String,
    pub min_confirmations: i64,
    pub hold_timeout_minutes: i64,
}

/// Fiat deposit/withdrawal method.
///
/// The `description` and `instructions` fields are documented as required
/// in the TokenSpot API docs but may be omitted by the live API. Both are
/// marked `#[serde(default)]` to handle this gracefully.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FiatMethod {
    pub id: i64,
    pub direction: String,
    pub currency: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub instructions: String,
    pub min_amount: String,
    pub max_amount: String,
    pub rounding: String,
    pub fee: String,
    pub fee_fixed: String,
    pub fee_limit: String,
}

// ============================================================
// Trading
// ============================================================

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Market {
    pub symbol: String,
    pub name: String,
    pub ask_unit: String,
    pub bid_unit: String,
    pub min_ask: String,
    pub min_bid: String,
    pub maker_fee: String,
    pub taker_fee: String,
}

/// Market trade from the public API.
///
/// Note: The TokenSpot API docs show `id` as a JSON number, but the live
/// API returns it as a string. Both shapes deserialize via the lenient
/// ID visitor.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct MarketTrade {
    /// Trade identifier — opaque; passed through as a string in its native
    /// wire form (hex on the live API; numbers stringify), so float-based
    /// consumers cannot corrupt these >2^53 values (see README →
    /// "Large IDs are strings").
    #[serde(deserialize_with = "id_string_from_number_or_string")]
    pub id: String,
    pub price: String,
    pub amount: String,
    pub total: String,
    pub symbol: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Depth {
    pub timestamp: i64,
    pub asks: Vec<DepthEntry>,
    pub bids: Vec<DepthEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DepthEntry {
    pub price: String,
    pub volume: String,
    pub amount: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Kline {
    pub close: DecimalNumber,
    pub high: DecimalNumber,
    pub low: DecimalNumber,
    pub open: DecimalNumber,
    pub time: i64,
    pub volume: DecimalNumber,
}

/// A trade within pending kline data. Fields are all optional because
/// the API documentation does not formally specify the structure.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct PendingTrade {
    /// Trade identifier (same 56-bit class as `MarketTrade.id`) — serialized
    /// as a JSON *string*; input accepts numbers or strings.
    #[serde(default, deserialize_with = "opt_string_from_number_or_string")]
    pub id: Option<String>,
    #[serde(default)]
    pub price: Option<String>,
    #[serde(default)]
    pub amount: Option<String>,
    #[serde(default)]
    pub total: Option<String>,
    #[serde(default)]
    pub side: Option<OrderSide>,
    #[serde(default)]
    pub created_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct KlinePending {
    pub k: Vec<Kline>,
    pub trades: Vec<PendingTrade>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct MyTrade {
    pub id: String,
    /// Order identifier — opaque; passed through as a string in its native
    /// wire form (hex on the live API; see README → "Large IDs are strings").
    #[serde(deserialize_with = "id_string_from_number_or_string")]
    pub order_id: String,
    pub symbol: String,
    pub is_maker: bool,
    pub price: String,
    pub amount: String,
    pub total: String,
    pub fee: String,
    pub fee_size: String,
    pub created_at: String,
    pub side: OrderSide,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Order {
    pub id: String,
    #[serde(default)]
    pub client_order_id: Option<String>,
    pub symbol: String,
    pub remaining_volume: String,
    pub executed_volume: String,
    // The docs' own place-order example returns volume/price as JSON numbers while the
    // live API sends strings — the same docs-vs-live divergence trades_count/avg_price
    // absorb below; a docs-documented shape must not fail deserialization.
    #[serde(deserialize_with = "id_string_from_number_or_string")]
    pub volume: String,
    pub side: OrderSide,
    #[serde(rename = "type")]
    pub order_type: OrderType,
    pub status: OrderStatus,
    #[serde(deserialize_with = "id_string_from_number_or_string")]
    pub price: String,
    pub funds_received: String,
    pub funds_fee: String,
    #[serde(deserialize_with = "count_from_number_or_string")]
    pub trades_count: i64,
    pub avg_price: DecimalNumber,
    pub executed_amount: String,
    pub quote_amount: String,
    pub created_at: String,
    pub updated_at: String,
}

// ============================================================
// TokenSpot Codes
// ============================================================

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct CodeFee {
    pub currency: String,
    pub withdraw_fee: String,
    pub deposit_fee: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TokenSpotCode {
    pub id: String,
    pub code: String,
    #[serde(default)]
    pub client_id: Option<String>,
    pub currency: String,
    pub amount: String,
    pub used: bool,
    /// Present in create/deposit responses; absent from details/cancel responses.
    #[serde(default)]
    pub fee: Option<String>,
    pub created_at: String,
    pub used_at: Option<String>,
    /// Output-only masking disclosure — see `DepositAddress::masking_note`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub masking_note: Option<String>,
}

// ============================================================
// Deposit Addresses
// ============================================================

/// Deposit address from the API.
/// Note: API response uses `blockchain` field, but request params use `chain`.
///
/// The `currency` field rides as an `Option`: present in create/history/last
/// responses and — per the docs re-read — also shown on
/// `/deposit_address/info` examples (earlier live observation saw it absent
/// there); the lenient default absorbs either wire shape.
///
/// Note: The TokenSpot API docs show `id` as a JSON number, but the live
/// API returns it as a hex string on the GET endpoints (e.g., `"0123456789ABCD"` — synthetic).
/// The id is opaque: this struct passes it through as a string in whatever
/// form it arrives (hex verbatim, casing preserved; numbers stringified — no
/// base conversion), which also makes corruption by float-based consumers
/// (>2^53 values) impossible. See README → "Large IDs are strings".
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DepositAddress {
    #[serde(deserialize_with = "id_string_from_number_or_string")]
    pub id: String,
    pub address: Option<String>,
    /// Blockchain network name (returned as `blockchain` by the API)
    pub blockchain: String,
    pub created_at: String,
    /// Present in create/history/last endpoints; absent from /deposit_address/info.
    #[serde(default)]
    pub currency: Option<String>,
    /// Output-only masking disclosure — never present on the upstream wire
    /// (`#[serde(default)]` absorbs its absence); set by the tool layer when
    /// masking is active so client LLMs see why the address is abbreviated
    /// and how to obtain the full value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub masking_note: Option<String>,
}

// ============================================================
// Deposits
// ============================================================

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Deposit {
    pub id: String,
    pub currency: String,
    #[serde(rename = "type")]
    pub deposit_type: DepositType,
    pub amount: String,
    pub fee: String,
    pub txid: Option<String>,
    // `#[serde(default)]` is REQUIRED alongside `deserialize_with`: a custom
    // deserializer suppresses Option's missing→None special case, so an absent
    // field would error. The docs declare `string|null` — absence is a legal
    // wire shape (found by the mock-upstream suite).
    #[serde(default, deserialize_with = "opt_string_from_number_or_string")]
    pub block_number: Option<String>,
    #[serde(default, deserialize_with = "opt_string_from_number_or_string")]
    pub confirmations: Option<String>,
    pub status: String,
    pub chain: Option<String>,
    pub address: Option<String>,
    pub created_at: String,
    pub completed_at: Option<String>,
    pub gateway_type: Option<String>,
    /// Output-only masking disclosure — see `DepositAddress::masking_note`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub masking_note: Option<String>,
}

// ============================================================
// Withdrawals
// ============================================================

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Withdrawal {
    pub id: String,
    pub currency: String,
    pub amount: String,
    pub fee: String,
    pub address: Option<String>,
    #[serde(default)]
    pub memo: Option<String>,
    pub status: String,
    pub chain: Option<String>,
    pub txid: Option<String>,
    // Same serde gotcha as Deposit::block_number — see the comment there.
    #[serde(default, deserialize_with = "opt_string_from_number_or_string")]
    pub block_number: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub completed_at: Option<String>,
    /// Output-only masking disclosure — see `DepositAddress::masking_note`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub masking_note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct WithdrawFee {
    pub currency: String,
    pub min_amount: String,
    pub fee: Vec<WithdrawFeeEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct WithdrawFeeEntry {
    #[serde(rename = "type")]
    pub fee_type: String,
    pub value: String,
}
