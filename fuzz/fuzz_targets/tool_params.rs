#![no_main]

use libfuzzer_sys::fuzz_target;
use single_tenant_crypto_exchange_mcp_server::mcp_tools::params::*;
use single_tenant_crypto_exchange_mcp_server::mcp_tools::websocket::StreamListParams;

// Fuzz all 28 tool parameter struct deserializations (27 in params.rs +
// StreamListParams in websocket.rs).
// Tool params are the direct deserialization boundary for MCP tool calls from
// untrusted clients. They use `#[serde(deny_unknown_fields)]` and some have
// required fields with non-string types (enums, i64). The fuzzer verifies serde
// never panics on adversarial JSON and that `deny_unknown_fields` rejects extras
// gracefully (returns Err, not panic).

fuzz_target!(|data: &[u8]| {
    if let Ok(json_str) = std::str::from_utf8(data) {
        // Shared / generic
        let _ = serde_json::from_str::<PaginationParams>(json_str);

        // Public market params
        let _ = serde_json::from_str::<SymbolParams>(json_str);
        let _ = serde_json::from_str::<MarketTradesParams>(json_str);
        let _ = serde_json::from_str::<KlineParams>(json_str);
        let _ = serde_json::from_str::<KlinePendingParams>(json_str);
        let _ = serde_json::from_str::<AssetTypeParams>(json_str);
        let _ = serde_json::from_str::<AssetIdParams>(json_str);

        // Account params
        let _ = serde_json::from_str::<CurrencyParams>(json_str);
        let _ = serde_json::from_str::<FiatMethodsParams>(json_str);

        // Trading params (destructive operations — highest priority)
        let _ = serde_json::from_str::<MyTradesParams>(json_str);
        let _ = serde_json::from_str::<PlaceOrderParams>(json_str);
        let _ = serde_json::from_str::<OrderIdParams>(json_str);
        let _ = serde_json::from_str::<CancelAllParams>(json_str);
        let _ = serde_json::from_str::<OrderHistoryParams>(json_str);

        // TokenSpot codes params (destructive — code creation/redemption)
        let _ = serde_json::from_str::<CreateCodeParams>(json_str);
        let _ = serde_json::from_str::<CodeStringParams>(json_str);
        let _ = serde_json::from_str::<CodeIdParams>(json_str);
        let _ = serde_json::from_str::<CodeHistoryParams>(json_str);

        // Deposit address params
        let _ = serde_json::from_str::<CreateDepositAddressParams>(json_str);
        let _ = serde_json::from_str::<DepositAddressIdParams>(json_str);
        let _ = serde_json::from_str::<DepositAddressHistoryParams>(json_str);
        let _ = serde_json::from_str::<ActiveAddressParams>(json_str);

        // Deposit params
        let _ = serde_json::from_str::<DepositHistoryParams>(json_str);
        let _ = serde_json::from_str::<DepositInfoParams>(json_str);

        // Withdrawal params (destructive — fund withdrawal)
        let _ = serde_json::from_str::<CreateWithdrawalParams>(json_str);
        let _ = serde_json::from_str::<WithdrawalIdParams>(json_str);
        let _ = serde_json::from_str::<WithdrawalHistoryParams>(json_str);

        // WebSocket stream params (lives in websocket.rs — same strict boundary)
        let _ = serde_json::from_str::<StreamListParams>(json_str);
    }
});
