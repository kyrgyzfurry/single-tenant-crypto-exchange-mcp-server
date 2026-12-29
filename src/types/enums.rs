use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Order side with dual-schema deserialization.
///
/// The TokenSpot API uses TWO different naming conventions depending on the endpoint:
/// - sell / buy — POST /spot/order (input params), GET /spot/my_trades
/// - ask / bid — POST /spot/order (response), GET /spot/order_history,
///   GET /spot/order_info, POST /spot/cancel_order
///
/// This enum accepts both via serde aliases so the MCP client sees a single schema.
/// Serialization always produces "buy" / "sell".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub enum OrderSide {
    #[serde(rename = "buy", alias = "bid")]
    Buy,
    #[serde(rename = "sell", alias = "ask")]
    Sell,
}

impl fmt::Display for OrderSide {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OrderSide::Buy => write!(f, "buy"),
            OrderSide::Sell => write!(f, "sell"),
        }
    }
}

/// Order status as returned by the TokenSpot API.
///
/// `Unknown`: forward-compatible fallback — a new upstream
/// status string deserializes to `Unknown` instead of failing the whole
/// `Order` response. Input filters (`OrderStatusFilter`) stay strict.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OrderStatus {
    New,
    Canceled,
    Filled,
    #[serde(rename = "partially filled")]
    PartiallyFilled,
    #[serde(other)]
    Unknown,
}

impl fmt::Display for OrderStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OrderStatus::New => write!(f, "new"),
            OrderStatus::Canceled => write!(f, "canceled"),
            OrderStatus::Filled => write!(f, "filled"),
            OrderStatus::PartiallyFilled => write!(f, "partially filled"),
            OrderStatus::Unknown => write!(f, "unknown"),
        }
    }
}

/// Deposit status as returned by the TokenSpot API
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DepositStatus {
    Submitted,
    Rejected,
    Accepted,
    Suspected,
    Fraudulent,
    Processing,
    Pending,
    Canceled,
    Review,
}

impl fmt::Display for DepositStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DepositStatus::Submitted => write!(f, "submitted"),
            DepositStatus::Rejected => write!(f, "rejected"),
            DepositStatus::Accepted => write!(f, "accepted"),
            DepositStatus::Suspected => write!(f, "suspected"),
            DepositStatus::Fraudulent => write!(f, "fraudulent"),
            DepositStatus::Processing => write!(f, "processing"),
            DepositStatus::Pending => write!(f, "pending"),
            DepositStatus::Canceled => write!(f, "canceled"),
            DepositStatus::Review => write!(f, "review"),
        }
    }
}

/// Withdrawal status as returned by the TokenSpot API
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WithdrawalStatus {
    Prepared,
    Submitted,
    Rejected,
    Accepted,
    Suspected,
    Processing,
    Pending,
    Queued,
    Succeed,
    Canceled,
    Failed,
    Review,
    Confirming,
    Blocked,
}

impl fmt::Display for WithdrawalStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WithdrawalStatus::Prepared => write!(f, "prepared"),
            WithdrawalStatus::Submitted => write!(f, "submitted"),
            WithdrawalStatus::Rejected => write!(f, "rejected"),
            WithdrawalStatus::Accepted => write!(f, "accepted"),
            WithdrawalStatus::Suspected => write!(f, "suspected"),
            WithdrawalStatus::Processing => write!(f, "processing"),
            WithdrawalStatus::Pending => write!(f, "pending"),
            WithdrawalStatus::Queued => write!(f, "queued"),
            WithdrawalStatus::Succeed => write!(f, "succeed"),
            WithdrawalStatus::Canceled => write!(f, "canceled"),
            WithdrawalStatus::Failed => write!(f, "failed"),
            WithdrawalStatus::Review => write!(f, "review"),
            WithdrawalStatus::Confirming => write!(f, "confirming"),
            WithdrawalStatus::Blocked => write!(f, "blocked"),
        }
    }
}

/// Order status filter for query parameters.
/// Unlike `OrderStatus` (which matches API response values with `snake_case`),
/// this enum uses the exact values expected by the order history filter endpoint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub enum OrderStatusFilter {
    #[serde(rename = "new")]
    New,
    #[serde(rename = "canceled")]
    Canceled,
    #[serde(rename = "filled")]
    Filled,
    #[serde(rename = "partially filled")]
    PartiallyFilled,
}

impl fmt::Display for OrderStatusFilter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OrderStatusFilter::New => write!(f, "new"),
            OrderStatusFilter::Canceled => write!(f, "canceled"),
            OrderStatusFilter::Filled => write!(f, "filled"),
            OrderStatusFilter::PartiallyFilled => write!(f, "partially filled"),
        }
    }
}

/// Order type: market or limit
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum OrderType {
    Market,
    Limit,
}

impl fmt::Display for OrderType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OrderType::Market => write!(f, "market"),
            OrderType::Limit => write!(f, "limit"),
        }
    }
}

/// Volume unit: base (asset being sold) or quote (asset being bought)
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum VolumeUnit {
    Base,
    Quote,
}

impl fmt::Display for VolumeUnit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VolumeUnit::Base => write!(f, "base"),
            VolumeUnit::Quote => write!(f, "quote"),
        }
    }
}

/// Sort order for paginated queries.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
pub enum SortOrder {
    #[default]
    #[serde(rename = "DESC")]
    Desc,
    #[serde(rename = "ASC")]
    Asc,
}

impl fmt::Display for SortOrder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SortOrder::Desc => write!(f, "DESC"),
            SortOrder::Asc => write!(f, "ASC"),
        }
    }
}

/// Asset type filter. Used in `AssetTypeParams` and `Asset`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub enum AssetType {
    #[serde(rename = "fiat")]
    Fiat,
    #[serde(rename = "coin")]
    Coin,
    /// Forward-compatible fallback. Note: `AssetType` is also
    /// the input filter type — an invalid filter value now deserializes to
    /// `Unknown` and is sent to the API (which the API then rejects in-band)
    /// rather than failing locally with `-32602`.
    #[serde(other, rename = "unknown")]
    Unknown,
}

impl fmt::Display for AssetType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AssetType::Fiat => write!(f, "fiat"),
            AssetType::Coin => write!(f, "coin"),
            AssetType::Unknown => write!(f, "unknown"),
        }
    }
}

/// Fiat operation direction filter.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub enum FiatDirection {
    #[serde(rename = "deposit")]
    Deposit,
    #[serde(rename = "withdraw")]
    Withdraw,
}

impl fmt::Display for FiatDirection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FiatDirection::Deposit => write!(f, "deposit"),
            FiatDirection::Withdraw => write!(f, "withdraw"),
        }
    }
}

/// Boolean-as-string filter. Used in CodeHistoryParams.used and similar fields.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub enum StringBool {
    #[serde(rename = "true")]
    True,
    #[serde(rename = "false")]
    False,
}

impl fmt::Display for StringBool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StringBool::True => write!(f, "true"),
            StringBool::False => write!(f, "false"),
        }
    }
}

/// Type of deposit: coin (cryptocurrency) or fiat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum DepositType {
    Coin,
    Fiat,
    /// Forward-compatible fallback: response-side enum only.
    #[serde(other)]
    Unknown,
}

impl fmt::Display for DepositType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DepositType::Coin => write!(f, "coin"),
            DepositType::Fiat => write!(f, "fiat"),
            DepositType::Unknown => write!(f, "unknown"),
        }
    }
}
