#![no_main]

use libfuzzer_sys::fuzz_target;
use single_tenant_crypto_exchange_mcp_server::utils::address_masker::{
    mask_address, mask_code, mask_fiat_address, mask_sensitive, MaskKind,
};

// Fuzz the address/code maskers.
// All four functions use bounds-checked slicing (`&s[..4]`, `&s[s.len()-3..]`) guarded
// by length checks. The fuzzer verifies the guards never panic on edge-length inputs,
// including multi-byte UTF-8 where byte length ≠ character count.

fuzz_target!(|data: &[u8]| {
    if let Ok(s) = std::str::from_utf8(data) {
        // Direct maskers — these always run regardless of env var.
        let _ = mask_address(Some(s));
        let _ = mask_fiat_address(Some(s));
        let _ = mask_code(s);

        // `mask_sensitive` dispatches on MaskKind. When masking is enabled (default),
        // it calls the three direct maskers above; we cover all three branches.
        let _ = mask_sensitive(Some(s), MaskKind::Crypto);
        let _ = mask_sensitive(Some(s), MaskKind::Fiat);
        let _ = mask_sensitive(Some(s), MaskKind::Code);
    }
});
