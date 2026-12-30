//! Tool parameter structs — the deserialization boundary for MCP tool calls
//! from untrusted clients.
//!
//! Design decision: identifiers stay plain
//! `String`, validated at the boundary by `utils::validators`, rather than
//! `Symbol`/`Currency`/`Address`/`Chain` newtypes. Newtypes were considered
//! and **deferred**: the validation layer already centralizes the rules, the
//! cross-argument mix-up class is guarded by per-field validation + tests,
//! and the refactor would touch every tool signature for no behavior gain.
//! Revisit if the tool surface grows substantially.
use crate::types::{
    AssetType, DepositStatus, FiatDirection, OrderSide, OrderStatusFilter, OrderType, SortOrder, StringBool,
    VolumeUnit, WithdrawalStatus,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

// ============================================================
// Shared / Generic Params
// ============================================================

/// Pagination parameters common to history endpoints
///
/// Strict like every param struct (the client speaks here): unknown keys
/// inside the `pagination` object are rejected, not silently dropped — a
/// hallucinated `pageSize` must fail loudly (`-32602`, model self-corrects)
/// rather than run with the default limit while the model believes its
/// parameter worked. serde's `deny_unknown_fields` does NOT propagate from
/// outer structs, which is why this nested struct carries its own.
/// NOTE: no `#[serde(flatten)]` may enter this tree — serde forbids the
/// flatten + deny combination (outer or inner).
#[derive(Deserialize, Serialize, JsonSchema, Default, Clone)]
#[serde(deny_unknown_fields)]
pub struct PaginationParams {
    /// Filter by start time (ISO 8601 datetime string)
    #[serde(default)]
    pub start_time: Option<String>,
    /// Filter by end time (ISO 8601 datetime string)
    #[serde(default)]
    pub end_time: Option<String>,
    /// Sort order: 'ASC' or 'DESC' (default: DESC)
    #[serde(default)]
    pub order_by: Option<SortOrder>,
    /// Start ID for cursor-based pagination
    #[serde(default)]
    pub start_id: Option<String>,
    /// End ID for cursor-based pagination
    #[serde(default)]
    pub end_id: Option<String>,
    /// Max number of records to return (max 1000)
    #[serde(default)]
    pub limit: Option<i64>,
}

// ============================================================
// Public Market Params
// ============================================================

/// Trading pair symbol, e.g. 'btcusd', 'ethusdt', 'btcusdt'
#[derive(Deserialize, Serialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct SymbolParams {
    /// Trading pair symbol, e.g. 'btcusd', 'ethusdt'
    pub symbol: String,
}

/// Parameters for market trades endpoint
#[derive(Deserialize, Serialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct MarketTradesParams {
    /// Trading pair symbol, e.g. 'btcusd', 'ethusdt'
    pub symbol: String,
    /// Pagination controls
    #[serde(default)]
    pub pagination: PaginationParams,
}

/// Parameters for kline (candlestick) endpoint.
///
/// Uses time-based pagination (`time_from`, `time_to`) instead of cursor-based
/// `PaginationParams` because kline data is indexed by time and candle period,
/// not by record ID. The `limit` field caps the number of candles returned.
#[derive(Deserialize, Serialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct KlineParams {
    /// Trading pair symbol, e.g. 'btcusd', 'ethusdt'
    pub symbol: String,
    /// Candlestick period in minutes: 1, 5, 15, 30, 60, 120, 240, 360, 720, 1440, 4320, 10080
    #[serde(default)]
    pub period: Option<i64>,
    /// Start time as UNIX timestamp in seconds
    #[serde(default)]
    pub time_from: Option<i64>,
    /// End time as UNIX timestamp in seconds
    #[serde(default)]
    pub time_to: Option<i64>,
    /// Number of data points to return
    #[serde(default)]
    pub limit: Option<i64>,
}

/// Parameters for kline with pending trades.
///
/// Uses time-based pagination like `KlineParams` — see its docs for why
/// cursor-based `PaginationParams` is not used here.
#[derive(Deserialize, Serialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct KlinePendingParams {
    /// Trading pair symbol, e.g. 'btcusd', 'ethusdt'
    pub symbol: String,
    /// Trade ID to start from
    pub trade_id: i64,
    /// Candlestick period in minutes: 1, 5, 15, 30, 60, 120, 240, 360, 720, 1440, 4320, 10080
    #[serde(default)]
    pub period: Option<i64>,
    /// Start time as UNIX timestamp in seconds
    #[serde(default)]
    pub time_from: Option<i64>,
    /// End time as UNIX timestamp in seconds
    #[serde(default)]
    pub time_to: Option<i64>,
    /// Number of data points to return
    #[serde(default)]
    pub limit: Option<i64>,
}

/// Filter assets by type
#[derive(Deserialize, Serialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct AssetTypeParams {
    /// Asset type filter: 'fiat' or 'coin'
    #[serde(default)]
    pub r#type: Option<AssetType>,
}

/// Asset lookup by ID
#[derive(Deserialize, Serialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct AssetIdParams {
    /// Currency identifier, e.g. 'btc', 'eth', 'usdt'
    pub id: String,
}

// ============================================================
// Account Params
// ============================================================

/// Currency-specific query
#[derive(Deserialize, Serialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct CurrencyParams {
    /// Currency code, e.g. 'btc', 'usd', 'usdt', 'eth'
    pub currency: String,
}

/// Fiat method query
#[derive(Deserialize, Serialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct FiatMethodsParams {
    /// Currency code, e.g. 'usd', 'eur'
    pub currency: String,
    /// Direction filter: 'deposit' or 'withdraw'
    #[serde(default)]
    pub direction: Option<FiatDirection>,
}

// ============================================================
// Trading Params
// ============================================================

/// My trades history parameters
#[derive(Deserialize, Serialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct MyTradesParams {
    /// Trading pair symbol filter (optional)
    #[serde(default)]
    pub symbol: Option<String>,
    /// Pagination controls
    #[serde(default)]
    pub pagination: PaginationParams,
}

/// Place a new order
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlaceOrderParams {
    /// Trading pair symbol, e.g. 'btcusd', 'ethusdt'
    pub symbol: String,
    /// Order side
    pub side: OrderSide,
    /// Order volume/amount
    pub volume: String,
    /// Order type
    pub r#type: OrderType,
    /// Volume unit: base (asset being sold) or quote (asset being bought)
    pub volume_unit: VolumeUnit,
    /// Price (required for limit orders)
    #[serde(default)]
    pub price: Option<String>,
    /// Custom client-assigned order ID
    #[serde(default)]
    pub client_order_id: Option<String>,
}

/// Order lookup by exchange ID or client ID
#[derive(Deserialize, Serialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct OrderIdParams {
    /// Exchange order ID
    #[serde(default)]
    pub id: Option<String>,
    /// Client-assigned order ID
    #[serde(default)]
    pub client_order_id: Option<String>,
}

/// Cancel all orders filter
#[derive(Deserialize, Serialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct CancelAllParams {
    /// Filter by trading pair symbol
    #[serde(default)]
    pub symbol: Option<String>,
    /// Filter by currency
    #[serde(default)]
    pub currency: Option<String>,
    /// Filter by side: 'buy' or 'sell'
    #[serde(default)]
    pub side: Option<OrderSide>,
}

/// Order history parameters
#[derive(Deserialize, Serialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct OrderHistoryParams {
    /// Trading pair symbol, e.g. 'btcusd', 'ethusdt'
    pub symbol: String,
    /// Filter by status: 'new', 'canceled', 'filled', 'partially filled'
    #[serde(default)]
    pub status: Option<OrderStatusFilter>,
    /// Pagination controls
    #[serde(default)]
    pub pagination: PaginationParams,
}

// ============================================================
// TokenSpot Codes Params
// ============================================================

/// Create a new TokenSpot code
#[derive(Deserialize, Serialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct CreateCodeParams {
    /// Currency code, e.g. 'usd', 'eur'
    pub currency: String,
    /// Amount to encode
    pub amount: String,
    /// Optional client-assigned ID
    #[serde(default)]
    pub client_id: Option<String>,
}

/// Redeem a TokenSpot code
#[derive(Deserialize, Serialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct CodeStringParams {
    /// The TokenSpot code string to redeem
    pub code: String,
}

/// Lookup by TokenSpot code ID
#[derive(Deserialize, Serialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct CodeIdParams {
    /// TokenSpot code identifier
    pub id: String,
}

/// TokenSpot code history parameters
#[derive(Deserialize, Serialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct CodeHistoryParams {
    /// Filter by currency
    #[serde(default)]
    pub currency: Option<String>,
    /// Filter by usage status: 'true' or 'false'
    #[serde(default)]
    pub used: Option<StringBool>,
    /// Pagination controls
    #[serde(default)]
    pub pagination: PaginationParams,
}

// ============================================================
// Deposit Address Params
// ============================================================

/// Create a deposit address
#[derive(Deserialize, Serialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct CreateDepositAddressParams {
    /// Currency code, e.g. 'btc', 'eth'
    pub currency: String,
    /// Blockchain network name, e.g. 'btc', 'ethereum', 'tron'
    pub chain: String,
}

/// Deposit address lookup by ID
#[derive(Deserialize, Serialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct DepositAddressIdParams {
    /// Deposit address identifier — the hex-string form the API issues
    /// (echo it verbatim from `tokenspot_get_deposit_addresses` or
    /// `tokenspot_get_active_address`). A JSON number is stringified, never
    /// base-converted: the API looks ids up in the exact form it issued them.
    #[serde(deserialize_with = "crate::types::decimal::id_string_from_number_or_string")]
    pub id: String,
}

/// Deposit address history filter.
///
/// At least one of `chain` or `currency` is required (docs: either suffices,
/// the API rejects unfiltered requests with a 500). Enforced at the tool layer.
#[derive(Deserialize, Serialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct DepositAddressHistoryParams {
    /// Filter by blockchain network (e.g. 'bitcoin', 'tron')
    #[serde(default)]
    pub chain: Option<String>,
    /// Filter by currency (e.g. 'btc', 'usdt')
    #[serde(default)]
    pub currency: Option<String>,
}

/// Active address lookup
#[derive(Deserialize, Serialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct ActiveAddressParams {
    /// Blockchain network name, e.g. 'btc', 'ethereum'
    pub chain: String,
    /// Currency code, e.g. 'btc', 'eth'
    pub currency: String,
}

// ============================================================
// Deposit Params
// ============================================================

/// Deposit history parameters
#[derive(Deserialize, Serialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct DepositHistoryParams {
    /// Filter by currency
    #[serde(default)]
    pub currency: Option<String>,
    /// Filter by blockchain network
    #[serde(default)]
    pub chain: Option<String>,
    /// Filter by status: 'submitted', 'rejected', 'accepted', 'suspected', 'fraudulent', 'processing', 'pending', 'canceled', 'review'
    #[serde(default)]
    pub status: Option<DepositStatus>,
    /// Pagination controls
    #[serde(default)]
    pub pagination: PaginationParams,
}

/// Deposit lookup by ID or txid
#[derive(Deserialize, Serialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct DepositInfoParams {
    /// Deposit ID
    #[serde(default)]
    pub id: Option<String>,
    /// Blockchain transaction ID
    #[serde(default)]
    pub txid: Option<String>,
}

// ============================================================
// Withdrawal Params
// ============================================================

/// Create a crypto withdrawal
#[derive(Deserialize, Serialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct CreateWithdrawalParams {
    /// Currency code, e.g. 'btc', 'eth'
    pub currency: String,
    /// Blockchain network name, e.g. 'btc', 'ethereum', 'tron'
    pub chain: String,
    /// Amount to withdraw
    pub amount: String,
    /// Destination wallet address
    pub address: String,
    /// Memo/tag (required for some currencies like XRP, XLM)
    #[serde(default)]
    pub memo: Option<String>,
}

/// Withdrawal lookup by ID
#[derive(Deserialize, Serialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct WithdrawalIdParams {
    /// Withdrawal identifier
    pub id: String,
}

/// Withdrawal history parameters
#[derive(Deserialize, Serialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct WithdrawalHistoryParams {
    /// Filter by currency
    #[serde(default)]
    pub currency: Option<String>,
    /// Filter by blockchain network
    #[serde(default)]
    pub chain: Option<String>,
    /// Filter by status: 'prepared', 'submitted', 'rejected', 'accepted', 'suspected', 'processing', 'pending', 'queued', 'succeed', 'canceled', 'failed', 'review', 'confirming', 'blocked'
    #[serde(default)]
    pub state: Option<WithdrawalStatus>,
    /// Pagination controls
    #[serde(default)]
    pub pagination: PaginationParams,
}
