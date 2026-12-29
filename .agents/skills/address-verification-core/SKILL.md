---
name: address-verification-core
description: "Shared primitives for blockchain address verification: base58check, bech32/bech32m (BIP-173/350), keccak-256/EIP-55 hashing, constants registry, and source discipline. Use when implementing or reviewing address validation for any chain, or when checking a checksum by hand. Keywords: address verification, base58check, base58, bech32, bech32m, keccak, sha3, EIP-55, checksum, constants, test vectors, BIP-173, BIP-350"
license: Apache-2.0
metadata:
  last-reviewed: 2026-12-20
---

# Address Verification — Shared Primitives

Chain-agnostic encoding and checksum primitives used by the per-chain verification skills
(`address-verification-{btc,evm,tron}`). Nothing here is exchange-specific.

## Source discipline (read first)

- **Never transcribe a constant or a test vector from memory.** Pull it from the linked
  specification at implementation time and record the source next to it.
- Standing lesson (2026-12-20): a bech32m constant was miswritten from memory
  (`0x2bc812a5`) and corrected against the BIP (`0x2bc830a3`). The registry below is the
  single authoritative copy in this skill family; every other document defers to it.
- Vectors carry a status tag: `spec-verbatim` (copied from the normative text) or
  `verify-before-use` (widely cited; confirm against the spec before relying on it).

## Constants registry

| Constant | Value | Source | Status |
|---|---|---|---|
| Bech32 checksum constant (BIP-173) | `1` | bitcoin.org/bip/173 | spec-verbatim |
| Bech32m checksum constant (BIP-350) | `0x2bc830a3` | bitcoin.org/bip/350 | spec-verbatim |
| Bech32 charset (data part) | `qpzry9x8gf2tvdw0s3jn54khce6mua7l` | BIP-173 | spec-verbatim |
| Base58 alphabet (Bitcoin/TRON) | `123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz` | Bitcoin wiki / TRON docs | spec-verbatim |
| keccak-256 of the empty string | `c5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470` | ubiquitously published (Ethereum tooling tests) | verify-before-use — a transcribed `…456` ending was corrected; the implementation's test pin caught it |
| TRON address version byte | `0x41` | TRON documentation | spec-verbatim |
| Bitcoin mainnet version bytes | `0x00` (P2PKH), `0x05` (P2SH) | Bitcoin protocol documentation | spec-verbatim |
| Bitcoin testnet version bytes (reject) | `0x6f` (P2PKH), `0xc4` (P2SH) | Bitcoin protocol documentation | spec-verbatim |

## base58check

Encoding for Bitcoin legacy and TRON addresses. Payload = version byte + data bytes.

1. Interpret the string in the base58 alphabet as a big-endian integer.
2. Serialize to bytes; restore leading zero bytes as `0x00` (leading `1` characters).
3. The checksum is the first 4 bytes of `SHA-256(SHA-256(payload))` and must equal the
   final 4 bytes; on mismatch, reject — a mismatch is a transmission error.
4. The version byte selects the network and address type; reject wrong-network versions
   explicitly (see the chain skill).

Pitfall: Bitcoin's alphabet is not Ripple's alphabet. XRP addresses are base58 with a
different alphabet and are out of scope for these skills.

## bech32 and bech32m (BIP-173 / BIP-350)

Checksummed lower-case-only encoding for Bitcoin SegWit addresses (and, historically,
other chains' bech32 formats).

- Data part uses the 32-character charset above; the human-readable part (HRP, e.g. `bc`)
  is expanded as high bits, a zero separator, then low bits, and is covered by the checksum.
- The checksum is a BCH code over `GF(2^5)`: polymod of `hrp_expand(hrp) + data + 6 zeros`
  must equal the checksum constant — `1` for bech32, `0x2bc830a3` for bech32m.
- **Rules decoders must enforce:** reject mixed-case input entirely; at most 90 characters
  total; data characters must all be in the charset; the separator is the **last** `1` in the
  string; the data part carries at least 6 characters (the checksum); witness version 0 uses
  bech32 and versions 1–16 use bech32m — a mismatch between version family and checksum
  constant is invalid.
- SegWit addressing (Bitcoin) additionally constrains: first data character is the witness
  version (0–16); the converted program is 2–40 bytes; version 0 programs are exactly 20
  or 32 bytes.
- Correction temptation: resist it. BIP-173 is explicit: "an unfortunate side effect of
  error correction is that it erodes error detection: correction changes invalid inputs
  into valid inputs, but if more than a few errors were made then the valid input may not
  be the correct input." Reject; let the user re-copy.
- **Known bech32 mutation weakness:** for strings ending in `p`, inserting or deleting a
  `q` immediately before the final `p` preserves the bech32 checksum (a length-extension
  weakness found in BIP-173's scheme). This is the concrete flaw that motivated BIP-350's
  bech32m; it remains inherent to bech32 v0 addresses. It is also why the per-chain skill
  binds the checksum family to the witness version instead of accepting "any bech32
  checksum".

## keccak-256 (and the SHA-3 trap)

EIP-55 and TRON addresses hash with **keccak-256** — the original Keccak submission — not
the finalized FIPS-202 SHA3-256.

- The only difference is padding: keccak appends `0x01 … 0x80`; SHA3-256 appends
  `0x06 … 0x80`. Same Keccak-f[1600] permutation, same 136-byte rate for 256-bit output.
- Computing SHA3-256 where keccak-256 is required produces different digests — this is the
  classic silent bug. Name the function `keccak256`, never `sha256_3`.
- EIP-55 usage: hash the lowercase hexadecimal address form (without `0x`); for each
  alphabetic character of the address, uppercase it if the corresponding hash nibble is
  8 or greater.
- If implementing in-house rather than through an audited crate, pin the implementation
  with the empty-string
  vector from the registry plus the EIP-55 reference set before anything else.

## Verification workflow (client-side, any language)

1. Identify the chain and its skill (`-btc`, `-evm`, `-tron`) and follow its ordered checks.
2. Use this skill for the primitive mechanics and the constants registry.
3. Record what you verified: the address form, the checksum result, and the vector source.
4. A fail-closed result is final: never "repair" an address, never propose corrections.

## Pairs with

- `address-verification-{btc,evm,tron}` — the per-chain procedures.
- `exchange-mcp-server-conventions` / `exchange-mcp-server-security` / `exchange-mcp-server-testing` — repository rules
  that gate any implementation of these primitives.
- Normative sources: bitcoin.org/bip/173, bitcoin.org/bip/350, EIP-55
  (ethereum/EIPs), TRON developer documentation.
