#![no_main]

use libfuzzer_sys::fuzz_target;
use single_tenant_crypto_exchange_mcp_server::mcp_prompts::handlers::*;

fuzz_target!(|data: &[u8]| {
    if let Ok(json_str) = std::str::from_utf8(data) {
        // All 6 prompt arg structs should deserialize or fail gracefully — never panic.
        // This fuzz target validates serde resilience against untrusted MCP client input.
        let _ = serde_json::from_str::<TradingAnalysisArgs>(json_str);
        let _ = serde_json::from_str::<DepositGuideArgs>(json_str);
        let _ = serde_json::from_str::<PortfolioReviewArgs>(json_str);
        let _ = serde_json::from_str::<PlaceOrderGuidedArgs>(json_str);
        let _ = serde_json::from_str::<WithdrawGuidedArgs>(json_str);
        let _ = serde_json::from_str::<CancelOrderGuidedArgs>(json_str);
    }
});
