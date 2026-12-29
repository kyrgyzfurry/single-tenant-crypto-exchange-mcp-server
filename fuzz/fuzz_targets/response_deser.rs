#![no_main]

use libfuzzer_sys::fuzz_target;
use single_tenant_crypto_exchange_mcp_server::types::{
    AccountInfo, ApiError, ApiKeyInfo, Asset, Balance, Blockchain, CodeFee, Deposit,
    DepositAddress, Depth, Kline, Market, MarketTrade, MyTrade, Order, TokenSpotCode,
    WithdrawFee, Withdrawal,
};

// Fuzz the upstream-response deserialization boundary — the server→client
// twin of `tool_params.rs`. Every struct here is what the TokenSpot API
// returns: parsed via the hand-rolled lenient visitors (`decimal.rs`'s
// number-or-string / id-from-number-or-string / count visitors) that absorb
// the documented live-API drift (hex ids, string decimals, numeric block
// fields). This is precisely the layer where upstream shape changes bite,
// so the fuzzer verifies serde never panics on drifted or adversarial
// bodies — only graceful Err. Shapes mirror each endpoint's natural form
// (arrays where the API returns arrays, single objects where it doesn't).

fuzz_target!(|data: &[u8]| {
    if let Ok(json_str) = std::str::from_utf8(data) {
        // Account
        let _ = serde_json::from_str::<AccountInfo>(json_str);
        let _ = serde_json::from_str::<ApiKeyInfo>(json_str);
        let _ = serde_json::from_str::<Vec<Balance>>(json_str);

        // Public market data
        let _ = serde_json::from_str::<Vec<Market>>(json_str);
        let _ = serde_json::from_str::<Depth>(json_str);
        let _ = serde_json::from_str::<Vec<Kline>>(json_str);
        let _ = serde_json::from_str::<Vec<MarketTrade>>(json_str);
        let _ = serde_json::from_str::<Vec<Asset>>(json_str);
        let _ = serde_json::from_str::<Asset>(json_str);
        let _ = serde_json::from_str::<Vec<Blockchain>>(json_str);

        // Trading (private reads)
        let _ = serde_json::from_str::<Vec<MyTrade>>(json_str);
        let _ = serde_json::from_str::<Vec<Order>>(json_str);
        let _ = serde_json::from_str::<Order>(json_str);

        // Deposits
        let _ = serde_json::from_str::<Vec<DepositAddress>>(json_str);
        let _ = serde_json::from_str::<DepositAddress>(json_str);
        let _ = serde_json::from_str::<Vec<Deposit>>(json_str);
        let _ = serde_json::from_str::<Deposit>(json_str);

        // Withdrawals
        let _ = serde_json::from_str::<Vec<Withdrawal>>(json_str);
        let _ = serde_json::from_str::<Withdrawal>(json_str);
        let _ = serde_json::from_str::<Vec<WithdrawFee>>(json_str);

        // TokenSpot codes
        let _ = serde_json::from_str::<Vec<TokenSpotCode>>(json_str);
        let _ = serde_json::from_str::<TokenSpotCode>(json_str);
        let _ = serde_json::from_str::<Vec<CodeFee>>(json_str);

        // The error envelope itself (non-2xx bodies parse through ApiError)
        let _ = serde_json::from_str::<ApiError>(json_str);
    }
});