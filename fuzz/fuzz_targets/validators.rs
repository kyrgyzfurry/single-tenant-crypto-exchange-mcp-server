#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    // Only fuzz valid UTF-8 input
    if let Ok(s) = std::str::from_utf8(data) {
        // These functions should NEVER panic regardless of input
        let _ = single_tenant_crypto_exchange_mcp_server::utils::validate_currency(s);
        let _ = single_tenant_crypto_exchange_mcp_server::utils::validate_symbol(s);
        let _ = single_tenant_crypto_exchange_mcp_server::utils::validate_asset_id(s);
        let _ = single_tenant_crypto_exchange_mcp_server::utils::validate_positive_decimal(s, "amount");
        let _ = single_tenant_crypto_exchange_mcp_server::utils::validate_kline_period(s.parse::<i64>().ok());
        let _ = single_tenant_crypto_exchange_mcp_server::utils::validate_limit(s.parse::<i64>().ok());
        // Also covers the 4 additional validators (withdrawal_address, order_id, chain_name, memo)
        let _ = single_tenant_crypto_exchange_mcp_server::utils::validate_withdrawal_address(s);
        let _ = single_tenant_crypto_exchange_mcp_server::utils::validate_order_id(s);
        let _ = single_tenant_crypto_exchange_mcp_server::utils::validate_chain_name(s);
        let _ = single_tenant_crypto_exchange_mcp_server::utils::validate_memo(s);
        // Completion inputs (value + argument name) — the spec's "validate all
        // completion inputs" MUST (added at P0.5, after this target's original
        // ten). Split on NUL into the pair; no NUL means an empty argument
        // name, which is itself a rejection path.
        let pair: Vec<&str> = s.split('\0').collect();
        let _ = single_tenant_crypto_exchange_mcp_server::utils::validate_completion_input(
            pair[0],
            pair.get(1).copied().unwrap_or(""),
        );
        // Chain-aware checksum paths (address-verification layer): each fixed
        // chain routes into a different decode family (base58check,
        // bech32/bech32m with family binding, EIP-55). No panic on any input.
        for chain in ["bitcoin", "btc", "bsc", "ethereum", "erc20", "tron", "trc20"] {
            let _ = single_tenant_crypto_exchange_mcp_server::utils::validate_withdrawal_address_for(s, Some(chain));
        }
    }
});
