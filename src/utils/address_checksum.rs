//! Chain-aware address checksum verification — the primitives layer beneath
//! `utils::validators` (the single validation entry point per the house rule;
//! this module supplies the decode/checksum mechanics).
//!
//! Sources (normative text fetched at implementation time — the
//! `address-verification-*` skills own the procedures and the
//! never-transcribe-from-memory discipline):
//! - BIP-173 (bech32) / BIP-350 (bech32m): charset, polymod, checksum
//!   constants, the witness-version↔checksum-family binding, length rules.
//! - EIP-55: the keccak-256 mixed-case checksum for EVM chains.
//! - Bitcoin base58check (double-SHA-256, first 4 bytes) and TRON's
//!   `0x41`-versioned variant.
//!
//! Vector provenance:
//! - `spec-verbatim`: copied from the fetched BIP-173 text and the EIP-55
//!   test-case list.
//! - `spec-derived`: produced with the reference algorithms exactly as
//!   written in the fetched BIP-350/BIP-173 text (bech32m checksum creation,
//!   base58check) and re-verified by an independent decoder.
//!
//! Boundary (validation vs policy): everything here reports *validity only*.
//! Fund-safety policy (the burn/sample guard) stays in `validators.rs` and
//! runs BEFORE this layer — the TRON burn address, for instance, is
//! checksum-valid and must be refused by policy, not by decode.
//!
//! Keccak-256 is implemented in-house rather than pulled as a dependency:
//! its only consumer is the EIP-55 checksum, the permutation is fully
//! specified, and the implementation is pinned below by the complete EIP-55
//! reference set — a wrong digest fails the suite deterministically. Zero
//! supply-chain delta (house rule: avoid new dependencies).

/// bech32 data-part charset (BIP-173, spec-verbatim).
const BECH32_CHARSET: &[u8; 32] = b"qpzry9x8gf2tvdw0s3jn54khce6mua7l";
/// bech32 checksum constant (BIP-173, spec-verbatim).
const BECH32_CONST: u32 = 1;
/// bech32m checksum constant (BIP-350, spec-verbatim).
const BECH32M_CONST: u32 = 0x2bc830a3;
/// bech32 polymod generator constants (BIP-173, spec-verbatim).
const BECH32_GEN: [u32; 5] = [0x3b6a57b2, 0x26508e6d, 0x1ea119fa, 0x3d4233dd, 0x2a1462b3];

/// Bitcoin mainnet base58check version bytes (spec-verbatim).
const BTC_P2PKH_VERSION: u8 = 0x00;
const BTC_P2SH_VERSION: u8 = 0x05;
/// Bitcoin testnet version bytes — rejected with a loss-prevention message.
const BTC_TESTNET_VERSIONS: [u8; 2] = [0x6f, 0xc4];
/// TRON mainnet address version byte (TRON documentation, spec-verbatim).
const TRON_VERSION: u8 = 0x41;
/// Bitcoin base58 alphabet (Bitcoin/TRON share it; spec-verbatim).
const BASE58_ALPHABET: &[u8; 58] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";

// ── keccak-256 (in-house, vector-pinned) ────────────────────────────────────

/// Keccak-f[1600] round constants (the iota step), spec-verbatim.
const KECCAK_RC: [u64; 24] = [
    0x0000_0000_0000_0001,
    0x0000_0000_0000_8082,
    0x8000_0000_0000_808A,
    0x8000_0000_8000_8000,
    0x0000_0000_0000_808B,
    0x0000_0000_8000_0001,
    0x8000_0000_8000_8081,
    0x8000_0000_0000_8009,
    0x0000_0000_0000_008A,
    0x0000_0000_0000_0088,
    0x0000_0000_8000_8009,
    0x0000_0000_8000_000A,
    0x0000_0000_8000_808B,
    0x8000_0000_0000_008B,
    0x8000_0000_0000_8089,
    0x8000_0000_0000_8003,
    0x8000_0000_0000_8002,
    0x8000_0000_0000_0080,
    0x0000_0000_0000_800A,
    0x8000_0000_8000_000A,
    0x8000_0000_8000_8081,
    0x8000_0000_0000_8080,
    0x0000_0000_8000_0001,
    0x8000_0000_8000_8008,
];
/// Rho rotation offsets, folded into the combined rho+pi step (spec-verbatim).
const KECCAK_RHO: [u32; 24] = [
    1, 3, 6, 10, 15, 21, 28, 36, 45, 55, 2, 14, 27, 41, 56, 8, 25, 43, 62, 18, 39, 61, 20, 44,
];
/// Pi lane permutation for the combined rho+pi step (spec-verbatim).
const KECCAK_PI: [usize; 24] = [
    10, 7, 11, 17, 18, 3, 5, 16, 8, 21, 24, 4, 15, 23, 19, 13, 12, 2, 20, 14, 22, 9, 6, 1,
];

/// The Keccak-f[1600] permutation (24 rounds of θ ρ π χ ι).
fn keccak_f1600(a: &mut [u64; 25]) {
    for rc in KECCAK_RC {
        // θ
        let mut c = [0u64; 5];
        for x in 0..5 {
            c[x] = a[x] ^ a[x + 5] ^ a[x + 10] ^ a[x + 15] ^ a[x + 20];
        }
        for x in 0..5 {
            let d = c[(x + 4) % 5] ^ c[(x + 1) % 5].rotate_left(1);
            for y in 0..5 {
                a[5 * y + x] ^= d;
            }
        }
        // ρ + π (combined: rotate and permute lanes in one pass)
        let mut last = a[1];
        for i in 0..24 {
            let j = KECCAK_PI[i];
            let tmp = a[j];
            a[j] = last.rotate_left(KECCAK_RHO[i]);
            last = tmp;
        }
        // χ
        for y in 0..5 {
            let row: [u64; 5] = [a[5 * y], a[5 * y + 1], a[5 * y + 2], a[5 * y + 3], a[5 * y + 4]];
            for x in 0..5 {
                a[5 * y + x] = row[x] ^ (!row[(x + 1) % 5] & row[(x + 2) % 5]);
            }
        }
        // ι
        a[0] ^= rc;
    }
}

/// XOR one rate-sized block into the state lanes (little-endian).
fn absorb_block(state: &mut [u64; 25], block: &[u8]) {
    for (i, lane) in block.as_chunks::<8>().0.iter().enumerate() {
        state[i] ^= u64::from_le_bytes(*lane);
    }
}

/// keccak-256 — the ORIGINAL Keccak padding (`0x01 … 0x80`), NOT FIPS-202
/// SHA3-256's `0x06 … 0x80`. Same permutation, different padding byte:
/// hashing with SHA3-256 here produces silently wrong EIP-55 checksums (the
/// classic trap the core skill warns about). Pinned by the complete EIP-55
/// reference set in the tests.
pub fn keccak256(data: &[u8]) -> [u8; 32] {
    const RATE: usize = 136; // 1088-bit rate for 256-bit output
    let mut state = [0u64; 25];
    let (blocks, remainder) = data.as_chunks::<RATE>();
    for block in blocks {
        absorb_block(&mut state, block);
        keccak_f1600(&mut state);
    }
    let mut block = [0u8; RATE];
    block[..remainder.len()].copy_from_slice(remainder);
    block[remainder.len()] ^= 0x01;
    block[RATE - 1] ^= 0x80;
    absorb_block(&mut state, &block);
    keccak_f1600(&mut state);
    let mut out = [0u8; 32];
    for (i, lane) in state.iter().take(4).enumerate() {
        out[i * 8..i * 8 + 8].copy_from_slice(&lane.to_le_bytes());
    }
    out
}

// ── base58check (Bitcoin legacy / TRON) ─────────────────────────────────────

/// Decode a base58check string and verify its checksum (first 4 bytes of
/// double-SHA-256 over the payload). Returns the payload WITHOUT the checksum.
/// Rejects non-alphabet characters (`0`, `O`, `I`, `l`) and mismatches.
pub(crate) fn base58check_decode(s: &str) -> Result<Vec<u8>, String> {
    // Big-number decode: little-endian limbs, schoolbook ×58 + digit.
    let mut number: Vec<u8> = Vec::new();
    for ch in s.bytes() {
        let val = BASE58_ALPHABET
            .iter()
            .position(|&a| a == ch)
            .ok_or_else(|| format!("address contains an invalid base58 character ('{}')", ch as char))?
            as u32;
        let mut carry = val;
        for b in &mut number {
            let x = u32::from(*b) * 58 + carry;
            *b = x as u8;
            carry = x >> 8;
        }
        while carry > 0 {
            number.push(carry as u8);
            carry >>= 8;
        }
    }
    // Leading '1' characters encode leading zero bytes.
    let zeros = s.bytes().take_while(|&c| c == b'1').count();
    let mut raw = vec![0u8; zeros];
    raw.extend(number.iter().rev());
    if raw.len() < 5 {
        return Err("address is too short to carry a base58 checksum".to_string());
    }
    let (payload, checksum) = raw.split_at(raw.len() - 4);
    let expected = sha256d(payload);
    if checksum != &expected[..4] {
        return Err("checksum mismatch — the address was mistyped. Re-copy it from the source.".to_string());
    }
    Ok(payload.to_vec())
}

/// Double SHA-256 (the base58check checksum function).
fn sha256d(data: &[u8]) -> [u8; 32] {
    use sha2::{Digest as _, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(data);
    let first = hasher.finalize();
    let mut second = Sha256::new();
    second.update(first);
    second.finalize().into()
}

// ── bech32 / bech32m (BIP-173 / BIP-350) ────────────────────────────────────

/// Which checksum family a decoded string carries — the witness version must
/// bind to exactly one of these (BIP-350).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Bech32Kind {
    Bech32,
    Bech32m,
}

/// bech32 polymod over GF(2^5) (BIP-173, spec-verbatim).
fn bech32_polymod(values: &[u8]) -> u32 {
    let mut chk: u32 = 1;
    for &v in values {
        let b = chk >> 25;
        chk = ((chk & 0x1ff_ffff) << 5) ^ u32::from(v);
        for (i, generator) in BECH32_GEN.iter().enumerate() {
            if (b >> i) & 1 == 1 {
                chk ^= generator;
            }
        }
    }
    chk
}

/// HRP expansion: high bits of each char, a zero separator, low bits.
fn hrp_expand(hrp: &str) -> Vec<u8> {
    let mut out: Vec<u8> = hrp.bytes().map(|b| b >> 5).collect();
    out.push(0);
    out.extend(hrp.bytes().map(|b| b & 31));
    out
}

/// Decode a bech32/bech32m string into (hrp, data values, checksum family).
///
/// Enforces the decoder rules: no mixed case (all-uppercase IS valid and is
/// converted to lowercase first — BIP-173), ≤ 90 characters total, HRP of
/// 1–83 ASCII characters in [33, 126], the separator is the LAST `1`, a data
/// part of at least 6 characters (the checksum), and every data character in
/// the charset. Failure of the polymod is a checksum mismatch, never a
/// correction candidate.
pub(crate) fn bech32_decode(s: &str) -> Result<(String, Vec<u8>, Bech32Kind), String> {
    let has_upper = s.bytes().any(|c| c.is_ascii_uppercase());
    let has_lower = s.bytes().any(|c| c.is_ascii_lowercase());
    if has_upper && has_lower {
        return Err(
            "mixed capitalization — bech32 addresses are all lower or all upper case; re-copy the address exactly."
                .to_string(),
        );
    }
    let lower = s.to_ascii_lowercase();
    if lower.len() > 90 {
        return Err("address is longer than the 90-character bech32 limit".to_string());
    }
    let sep = lower
        .rfind('1')
        .ok_or_else(|| "address has no bech32 separator ('1')".to_string())?;
    let hrp = &lower[..sep];
    if hrp.is_empty() || hrp.len() > 83 || !hrp.bytes().all(|b| (33..=126).contains(&b)) {
        return Err("address has an invalid bech32 human-readable part".to_string());
    }
    let data_part = &lower[sep + 1..];
    if data_part.len() < 6 {
        return Err("address data part is too short to carry a bech32 checksum".to_string());
    }
    let mut values = Vec::with_capacity(data_part.len());
    for ch in data_part.bytes() {
        let v = BECH32_CHARSET
            .iter()
            .position(|&c| c == ch)
            .ok_or_else(|| format!("address contains an invalid bech32 character ('{}')", ch as char))?
            as u8;
        values.push(v);
    }
    let polymod = bech32_polymod(
        &hrp_expand(hrp)
            .into_iter()
            .chain(values.iter().copied())
            .collect::<Vec<_>>(),
    );
    let kind = match polymod {
        p if p == BECH32_CONST => Bech32Kind::Bech32,
        p if p == BECH32M_CONST => Bech32Kind::Bech32m,
        _ => return Err("checksum mismatch — the address was mistyped. Re-copy it from the source.".to_string()),
    };
    Ok((hrp.to_string(), values, kind))
}

/// Strict 5-bit → 8-bit regrouping (BIP-173): leftover bits must be fewer
/// than 5 AND all zero.
fn convert_bits_5_to_8(data: &[u8]) -> Option<Vec<u8>> {
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;
    let mut out = Vec::with_capacity(data.len() * 5 / 8);
    for &v in data {
        acc = (acc << 5) | u32::from(v & 31);
        bits += 5;
        while bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xff) as u8);
        }
    }
    if bits >= 5 {
        return None; // too many leftover bits — non-canonical padding
    }
    if bits > 0 && acc & ((1u32 << bits) - 1) != 0 {
        return None; // nonzero padding — non-canonical
    }
    Some(out)
}

// ── per-chain verification procedures ───────────────────────────────────────

/// Verify a Bitcoin mainnet address (P2PKH `1…`, P2SH `3…`, SegWit `bc1…`,
/// Taproot/`v1+` `bc1p…`). Ordered per the `address-verification-btc` skill;
/// rejects at the first failing step with a casual-user-readable reason.
pub fn verify_bitcoin(address: &str) -> Result<(), String> {
    let lowered_prefix = address.get(0..3).map(|p| p.eq_ignore_ascii_case("bc1"));
    if lowered_prefix == Some(true) {
        return verify_segwit(address);
    }
    if address.starts_with('1') || address.starts_with('3') {
        let payload = base58check_decode(address)?;
        // The checksum (4 bytes) was verified and stripped in decode: a legacy
        // payload is version + 20-byte hash = 21 bytes.
        if payload.len() != 21 {
            return Err("address is not a spendable Bitcoin mainnet address form.".to_string());
        }
        let version = payload[0];
        if BTC_TESTNET_VERSIONS.contains(&version) {
            return Err(
                "testnet address — this wallet expects a Bitcoin mainnet address (starts with `1`, `3`, or `bc1`)."
                    .to_string(),
            );
        }
        if version != BTC_P2PKH_VERSION && version != BTC_P2SH_VERSION {
            return Err("unknown address version — not a spendable Bitcoin mainnet address form.".to_string());
        }
        return Ok(());
    }
    // Testnet look-alikes (`tb1…` bech32 and the `m`/`n`/`2` legacy prefixes)
    // are valid addresses on the wrong network — name the real failure rather
    // than falling through to the generic not-a-Bitcoin-form message.
    if address.get(0..3).unwrap_or("").eq_ignore_ascii_case("tb1")
        || matches!(address.as_bytes().first(), Some(b'm') | Some(b'n') | Some(b'2'))
    {
        return Err(
            "testnet address — this wallet expects a Bitcoin mainnet address (starts with `1`, `3`, or `bc1`)."
                .to_string(),
        );
    }
    Err("not a Bitcoin mainnet address form — expected `1…`, `3…`, or `bc1…`.".to_string())
}

/// SegWit path: HRP must be mainnet `bc`; the witness version binds the
/// checksum family (v0 → bech32, v1+ → bech32m — BIP-350); v0 programs are
/// exactly 20 or 32 bytes; v1 programs are exactly 32 bytes (BIP-341); all
/// programs are 2–40 bytes (BIP-141).
fn verify_segwit(address: &str) -> Result<(), String> {
    let (hrp, data, kind) = bech32_decode(address)?;
    match hrp.as_str() {
        "bc" => {}
        "tb" => {
            return Err(
                "testnet address — this wallet expects a Bitcoin mainnet address (starts with `1`, `3`, or `bc1`)."
                    .to_string(),
            );
        }
        _ => return Err("unknown address HRP — not a Bitcoin mainnet address form.".to_string()),
    }
    let version = data[0];
    if version > 16 {
        return Err("invalid witness version — not a spendable Bitcoin address form.".to_string());
    }
    // Family binding BEFORE program conversion (BIP-350): a wrong-family
    // checksum rejects with the binding message regardless of whether the
    // program bytes would convert canonically.
    if version == 0 && kind == Bech32Kind::Bech32m {
        return Err("checksum family mismatch — a v0 address must carry a bech32 checksum, not bech32m.".to_string());
    }
    if version >= 1 && kind == Bech32Kind::Bech32 {
        return Err(
            "checksum family mismatch — addresses for witness version 1+ must carry a bech32m checksum (BIP-350)."
                .to_string(),
        );
    }
    let program = convert_bits_5_to_8(&data[1..data.len() - 6])
        .ok_or_else(|| "address has non-canonical witness-program padding".to_string())?;
    if !(2..=40).contains(&program.len()) {
        return Err("invalid witness program length — not a spendable Bitcoin address form.".to_string());
    }
    match (version, program.len()) {
        (0, 20 | 32) => Ok(()),
        (0, _) => Err("invalid witness program length for a v0 address (must be 20 or 32 bytes).".to_string()),
        (1, 32) => Ok(()),
        (1, _) => Err("invalid witness program length for a v1 (Taproot) address (must be 32 bytes).".to_string()),
        _ => Ok(()), // v2–16: bech32m, 2–40 bytes
    }
}

/// Verify an EVM address (Ethereum, BSC, and every other EVM rail — one
/// format; the chain lives in the transaction). Per the
/// `address-verification-evm` skill: all-lowercase carries no verifiable
/// checksum and is accepted (the viem/SIWE convention); ANY uppercase
/// character makes the whole string checksum-verified via EIP-55 — including
/// all-uppercase input, which asserts nibbles ≥ 8.
pub fn verify_evm(address: &str) -> Result<(), String> {
    let body = address
        .strip_prefix("0x")
        .ok_or_else(|| "not a valid EVM address — expected `0x` followed by 40 hexadecimal characters.".to_string())?;
    if body.len() != 40 || !body.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("not a valid EVM address — expected `0x` followed by 40 hexadecimal characters.".to_string());
    }
    if body.bytes().all(|c| c.is_ascii_digit() || c.is_ascii_lowercase()) {
        return Ok(()); // no checksum information to verify
    }
    // Mixed-case or all-uppercase: evaluate EIP-55 over the lowercase body.
    // Character i maps to hash NIBBLE i (hex-string indexing, per the EIP's
    // reference implementation) — high nibble of byte i/2 when i is even,
    // low nibble when odd.
    let hash = keccak256(body.to_ascii_lowercase().as_bytes());
    for (i, c) in body.bytes().enumerate() {
        let nibble = if i % 2 == 0 {
            hash[i / 2] >> 4
        } else {
            hash[i / 2] & 0x0f
        };
        match c {
            b'a'..=b'f' if nibble >= 8 => {
                return Err(
                    "EIP-55 checksum mismatch — the address was mistyped. Re-copy it from the source.".to_string(),
                );
            }
            b'A'..=b'F' if nibble < 8 => {
                return Err(
                    "EIP-55 checksum mismatch — the address was mistyped. Re-copy it from the source.".to_string(),
                );
            }
            _ => {}
        }
    }
    Ok(())
}

/// Verify a TRON mainnet address: the base58 `T`-form ONLY. The hex `41`-form
/// and the `0x`-prefixed EVM twin are REJECTED — a documented workflow
/// decision, not a validity judgement (see the `address-verification-tron`
/// skill's design-disagreement section). The address goes to the API exactly
/// as typed — never converted.
pub fn verify_tron(address: &str) -> Result<(), String> {
    // Hex-form detection runs FIRST (the skill's step 0): 42 hex chars,
    // `41`-prefixed or `0x`-prefixed.
    let hex_body = address.strip_prefix("0x").unwrap_or(address);
    let is_41_prefixed =
        address.len() == 42 && address.starts_with("41") && address.bytes().skip(2).all(|c| c.is_ascii_hexdigit());
    let is_0x_prefixed =
        address.len() == 42 && address.starts_with("0x") && hex_body.bytes().all(|c| c.is_ascii_hexdigit());
    if is_41_prefixed || is_0x_prefixed {
        return Err(
            "use the base58 address — TRON addresses for withdrawals start with `T` (34 characters), not the hexadecimal node form.".to_string(),
        );
    }
    if !address.starts_with('T') || address.len() != 34 {
        return Err("not a TRON mainnet address form — expected a 34-character `T`-address.".to_string());
    }
    let payload = base58check_decode(address)?;
    // Checksum (4 bytes) verified and stripped in decode: the TRON payload is
    // version byte + 20-byte body = 21 bytes.
    if payload.len() != 21 || payload[0] != TRON_VERSION {
        return Err("wrong network version byte — this is not a TRON mainnet address.".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── keccak-256 + EIP-55 (the EIP-55 reference set is the true pin: a
    //    wrong digest fails every mixed-case vector below) ──────────────────

    /// The universally published keccak-256("") — the skills' registry carried
    /// a one-nibble typo here (`…456`); this test's failure against the
    /// implementation exposed it, and the value was web-verified and
    /// corrected in the skills in the same change. The pin works.
    #[test]
    fn keccak256_of_empty_string_matches_the_published_vector() {
        let digest = keccak256(b"");
        assert_eq!(
            hex::encode(digest),
            "c5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470"
        );
    }

    /// EIP-55 test cases, `spec-verbatim` (copied from the fetched EIP text).
    #[test]
    fn eip55_spec_vectors_all_verify() {
        // All caps — their checksummed form demands uppercase everywhere.
        assert!(verify_evm("0x52908400098527886E0F7030069857D2E4169EE7").is_ok());
        assert!(verify_evm("0x8617E340B3D01FA5F11F306F4090FD50E238070D").is_ok());
        // All lower — no checksum information to verify.
        assert!(verify_evm("0xde709f2102306220921060314715629080e2fb77").is_ok());
        assert!(verify_evm("0x27b1fdb04752bbc536007a920d24acb045561c26").is_ok());
        // Mixed — the checksummed forms.
        assert!(verify_evm("0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed").is_ok());
        assert!(verify_evm("0xfB6916095ca1df60bB79Ce92cE3Ea74c37c5d359").is_ok());
        assert!(verify_evm("0xdbF03B407c01E7cD3CBea99509d93f8DDDC8C6FB").is_ok());
        assert!(verify_evm("0xD1220A0cf47c7B9Be7A2E6BA89F429762e7b9aDb").is_ok());
    }

    #[test]
    fn eip55_rejects_case_mutations_and_wrong_all_upper() {
        // Single-character case mutation of a mixed-case vector: the case IS
        // the checksum, so any flip must reject.
        let err = verify_evm("0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAeD").unwrap_err();
        assert!(err.contains("EIP-55 checksum mismatch"), "got: {err}");
        // The all-uppercase form of a vector whose checksummed form is mixed:
        // uppercase asserts nibbles ≥ 8 — wrong for this address.
        let err = verify_evm("0x5AAEB6053F3E94C9B9A09F33669435E7EF1BEAED").unwrap_err();
        assert!(err.contains("EIP-55 checksum mismatch"), "got: {err}");
        // Structural rejects: missing prefix / bad length / bad charset.
        assert!(verify_evm("5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed").is_err());
        assert!(verify_evm("0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeA").is_err());
        assert!(verify_evm("0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAeG").is_err());
    }

    // ── Bitcoin: base58check + bech32/bech32m with family binding ───────────

    /// Legacy vectors are `spec-derived` (base58check over the BIP-173
    /// example pubkey hash, recomputed and independently re-verified).
    #[test]
    fn bitcoin_base58check_mainnet_versions_verify() {
        // P2PKH (version 0x00) and P2SH (version 0x05) — both accept.
        assert!(verify_bitcoin("1BgGZ9tcN4rm9KBzDn7KprQz87SZ26SAMH").is_ok());
        assert!(verify_bitcoin("3CNHUhP3uyB9EUtRLsmvFUmvGdjGdkTxJw").is_ok());
    }

    #[test]
    fn bitcoin_base58check_rejects_testnet_unknown_and_corruption() {
        // Testnet P2PKH (version 0x6f) — a valid address on the WRONG network.
        let err = verify_bitcoin("mrCDrCybB6J1vRfbwM5hemdJz73FwDBC8r").unwrap_err();
        assert!(err.contains("testnet"), "got: {err}");
        // Unknown version byte that still encodes to a `3`-prefixed form.
        let err = verify_bitcoin("3bhtTogLd9e23v2WNJ7Ejc3hu8zDKLQfRe").unwrap_err();
        assert!(err.contains("unknown address version"), "got: {err}");
        // Single-character corruption — checksum mismatch, fail-closed.
        let err = verify_bitcoin("1BgGZ9tcN4rm9KBzDn7KprQz87SZ26SAMB").unwrap_err();
        assert!(err.contains("checksum mismatch"), "got: {err}");
        // Non-alphabet character ('0', 'O', 'I', 'l' are not in base58).
        let err = verify_bitcoin("1BgGZ9tcN4rm9KBzDn7KprQz87SZ26SA0H").unwrap_err();
        assert!(err.contains("invalid base58 character"), "got: {err}");
        // Not a Bitcoin form at all.
        assert!(verify_bitcoin("T9yD14Nj9j7xAB4dbGeiX9h8unkKHxuWwb").is_err());
    }

    /// bech32 vectors `spec-verbatim` (BIP-173 "Examples" section, fetched);
    /// the v1 vector is `spec-derived` (BIP-350 reference checksum algorithm).
    #[test]
    fn bitcoin_segwit_v0_and_v1_verify_with_all_upper_accepted() {
        // BIP-173 canonical P2WPKH and P2WSH examples.
        assert!(verify_bitcoin("bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4").is_ok());
        assert!(verify_bitcoin("bc1qrp33g0q5c5txsp9arysrx4k6zdkfs4nce4xj0gdcccefvpysxf3qccfmv3").is_ok());
        // All-uppercase is VALID per BIP-173 (lowercased before verification) —
        // the rule this suite pins so no implementer over-rejects it.
        assert!(verify_bitcoin("BC1QW508D6QEJXTDG4Y5R3ZARVARY0C5XW7KV8F3T4").is_ok());
        // Taproot-class v1+ bech32m (spec-derived with the BIP-350 reference
        // algorithm, canonical zero-padded 5-bit groups).
        assert!(verify_bitcoin("bc1prp33g0q5c5txsp9arysrx4k6zdkfs4nce4xj0gdcccefvpysxf3qj0fj5d").is_ok());
    }

    #[test]
    fn bitcoin_segwit_rejects_family_mismatch_testnet_and_mixed_case() {
        // v0 program with a bech32m checksum — checksum VALID, family WRONG
        // (spec-derived mismatch vector; this is the exact partial-support
        // failure mode the btc skill warns about).
        let err = verify_bitcoin("bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kemeawh").unwrap_err();
        assert!(err.contains("family mismatch"), "got: {err}");
        // v1 program with a bech32 checksum — same binding, other direction.
        let err = verify_bitcoin("bc1prp33g0q5c5txsp9arysrx4k6zdkfs4nce4xj0gdcccefvpysxf3q8ne730").unwrap_err();
        assert!(err.contains("family mismatch"), "got: {err}");
        // Testnet HRP (`tb1…`) — valid bech32, wrong network.
        let err = verify_bitcoin("tb1qw508d6qejxtdg4y5r3zarvary0c5xw7kxpjzsx").unwrap_err();
        assert!(err.contains("testnet"), "got: {err}");
        // Mixed case — malformed per BIP-173, never case-folded into validity.
        let err = verify_bitcoin("Bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4").unwrap_err();
        assert!(err.contains("mixed capitalization"), "got: {err}");
        // Data-part charset violation ('b' is excluded from the charset).
        let err = verify_bitcoin("bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3tb").unwrap_err();
        assert!(err.contains("invalid bech32 character"), "got: {err}");
    }

    // ── TRON: T-form only, version byte as the network check ────────────────

    /// Vectors verified by an independent base58check round-trip (the burn
    /// family decodes to `0x41` + the FAQ-documented zero-prefix bodies).
    #[test]
    fn tron_checksum_valid_t_forms_verify() {
        // The burn address itself is checksum-VALID here — policy (the
        // validators-layer burn guard) rejects it, not decode. This assert
        // pins the validation/policy separation.
        assert!(verify_tron("T9yD14Nj9j7xAB4dbGeiX9h8unkKHxuWwb").is_ok());
        // FAQ-family zero-prefix forms (…0001 / …0002 / …dead).
        assert!(verify_tron("T9yD14Nj9j7xAB4dbGeiX9h8unkKLxmGkn").is_ok());
        assert!(verify_tron("T9yD14Nj9j7xAB4dbGeiX9h8unkKT76qbH").is_ok());
        assert!(verify_tron("T9yD14Nj9j7xAB4dbGeiX9h8upfCg3PBbY").is_ok());
    }

    #[test]
    fn tron_rejects_wrong_version_hex_form_and_corruption() {
        // 34-char T-form, checksum-valid, version byte 0x42 — wrong network.
        let err = verify_tron("Tjz5YKZdDySb7vPhqU6Mq8NufQSowbLGS9").unwrap_err();
        assert!(err.contains("version"), "got: {err}");
        // The hex `41`-form — well-formed TRON, rejected as a workflow rule.
        let err = verify_tron("4179444D19C052B73EE2286823AA83F8138CB7032F").unwrap_err();
        assert!(err.contains("base58"), "got: {err}");
        // The `0x`-prefixed EVM twin — same rejection.
        let err = verify_tron("0x79444D19C052B73EE2286823AA83F8138CB7032F").unwrap_err();
        assert!(err.contains("base58"), "got: {err}");
        // Single-character corruption — checksum mismatch.
        let err = verify_tron("T9yD14Nj9j7xAB4dbGeiX9h8unkKLxmGkm").unwrap_err();
        assert!(err.contains("checksum mismatch"), "got: {err}");
        // Wrong length.
        assert!(verify_tron("T9yD14Nj9j7xAB4dbGeiX9h8unkKLxm").is_err());
    }
}
