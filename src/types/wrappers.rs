use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::response_structs::*;

// ============================================================
// MCP Output Wrappers
// (MCP spec requires outputSchema root type 'object'; Vec and String fail)
// ============================================================

macro_rules! list_result {
    ($name:ident, $field:ident, $inner:ty) => {
        #[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
        pub struct $name {
            pub $field: Vec<$inner>,
        }
    };
}

list_result!(MarketListResult, markets, Market);
list_result!(MarketTradeListResult, trades, MarketTrade);
list_result!(KlineListResult, klines, Kline);
list_result!(AssetListResult, assets, Asset);
list_result!(BlockchainListResult, blockchains, Blockchain);
list_result!(WithdrawFeeListResult, fees, WithdrawFee);
list_result!(BalanceListResult, balances, Balance);
list_result!(FiatMethodListResult, methods, FiatMethod);
list_result!(MyTradeListResult, trades, MyTrade);
list_result!(OrderListResult, orders, Order);
list_result!(CodeFeeListResult, fees, CodeFee);

// Masked-element list results: hand-written (not `list_result!`) because they
// carry the optional output-only `masking_note` disclosure — one note per
// RESPONSE (never per row), set by the tool layer when masking is active and
// serialized away entirely when it is off. See `DepositAddress::masking_note`
// for the field contract.

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct CodeListResult {
    pub codes: Vec<TokenSpotCode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub masking_note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DepositAddressListResult {
    pub addresses: Vec<DepositAddress>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub masking_note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DepositListResult {
    pub deposits: Vec<Deposit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub masking_note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct WithdrawalListResult {
    pub withdrawals: Vec<Withdrawal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub masking_note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ServerTimeResult {
    pub server_time: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ClientIpResult {
    pub client_ip: String,
}

// ============================================================
// API Error
// ============================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiError {
    pub error: ApiErrorDetail,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiErrorDetail {
    pub code: String,
    pub message: String,
}
