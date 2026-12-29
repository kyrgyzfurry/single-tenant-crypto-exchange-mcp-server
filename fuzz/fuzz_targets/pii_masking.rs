#![no_main]

use libfuzzer_sys::fuzz_target;
use single_tenant_crypto_exchange_mcp_server::utils::pii_masker::{mask_email, mask_name, mask_network_mask, mask_user_id};

// Fuzz the PII maskers (docs-audited field set, 2026-10-27: email, nickname /
// API-key name, code client_id, network_mask). All four are pure string
// functions whose contracts promise never-panic on arbitrary input; they share
// the boundary helpers hardened by the 2026-09-09 masking campaign.
fuzz_target!(|data: &[u8]| {
    if let Ok(s) = std::str::from_utf8(data) {
        let _ = mask_email(Some(s));
        let _ = mask_name(Some(s));
        let _ = mask_user_id(Some(s));
        let _ = mask_network_mask(Some(s));
    }
});
