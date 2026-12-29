---
name: address-verification-btc
description: "Bitcoin address verification: legacy P2PKH/P2SH base58check, SegWit v0 bech32 (BIP-173), Taproot v1+ bech32m (BIP-350); mainnet-only rules, ordered checks, vectors, reject messages. Use when validating, implementing, or reviewing Bitcoin address handling. Keywords: bitcoin, btc, P2PKH, P2SH, segwit, bech32, bech32m, taproot, bc1, witness version, mainnet, testnet, checksum"
license: Apache-2.0
metadata:
  last-reviewed: 2026-12-20
---

# Bitcoin Address Verification

Primitives: `address-verification-core` (base58check, bech32/bech32m, constants).
Normative sources: bitcoin.org/bip/173, bitcoin.org/bip/350, Bitcoin protocol documentation.
Withdrawal rule: **mainnet only**; fail-closed on any checksum mismatch.

## The four address families

| Family | Form | Encoding | Version / HRP | Program |
|---|---|---|---|---|
| P2PKH | `1…` (26–35 chars) | base58check | version `0x00` | 20-byte pubkey hash |
| P2SH | `3…` (26–35 chars) | base58check | version `0x05` | 20-byte script hash |
| SegWit v0 | `bc1q…` | bech32 | HRP `bc`, witness version 0 | 20 or 32 bytes |
| Taproot / v1+ | `bc1p…` | bech32m | HRP `bc`, witness versions 1–16 | v1: exactly 32 bytes |

## Ordered validation procedure

Reject at the first failing step, with the step's reason:

1. **Charset and case:** reject mixed-case bech32 strings outright; base58check input must
   contain no `0`, `O`, `I`, `l` (not in the base58 alphabet).
2. **Family detection:** `bc1` prefix (case-insensitive for detection only — then lowercase)
   → SegWit path; `1`/`3` prefix → base58check path; otherwise reject "not a Bitcoin
   mainnet address form".
3. **Base58check path:** decode via the core skill (25-byte payload expected); version byte
   must be `0x00` or `0x05` — reject testnet versions (`0x6f`, `0xc4`) with "testnet
   address" and reject any other version as "unknown version byte".
4. **SegWit path:** enforce the 90-character cap; witness version 0–16; version 0 requires
   the bech32 checksum and a 20- or 32-byte program; versions 1–16 require the bech32m
   checksum (v1 program: exactly 32 bytes); program length must be 2–40 bytes.
5. **Mainnet HRP:** the HRP must be exactly `bc` — reject `tb` (testnet) with "testnet
   address".
6. **Checksum (all paths):** mismatch = reject, fail-closed, never propose a correction.

## Official vectors (starter set — pull the complete sets from the BIPs)

- `bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4` — BIP-173 canonical P2WPKH example;
  `spec-verbatim` (BIP-173, "Examples" section).
- Any single-character mutation of a valid address — always invalid by definition.
- **Before implementation, copy verbatim:** the BIP-173 valid and invalid vector lists and
  BIP-350's bech32m strings plus the witness-address vectors for versions 0–16 (they include
  wrong-checksum-family cases). Status: `verify-before-use` until copied from the BIP texts.
- Legacy base58check vectors: take from the Bitcoin protocol documentation/wiki base58 page;
  `verify-before-use` in this draft.

## Pitfalls

- **bech32m-for-v0 (or bech32-for-v1+)** — the checksum family is bound to the witness
  version; checking only "some bech32 checksum passes" accepts corrupt addresses.
- **Mixed-case bech32** must be rejected as malformed, not case-folded and accepted.
- **Testnet look-alikes:** `tb1…` strings and `m`/`n`/`2`-prefixed legacy forms are valid
  addresses on the wrong network; rejecting them is a loss-prevention rule, not pedantry.
- **Partial bech32 support is a documented real-world failure mode.** Tools that check
  "a bech32 checksum" without binding the checksum family to the witness version have
  rejected every valid Taproot address — mining firmware and a swap tool each rejected
  `bc1p…` input 100% of the time with "invalid address" errors (incidents 2021–2026).
  The step-4 family-binding rule prevents both wrong-reject (new formats) and
  wrong-accept (mismatched checksums). If a genuine address form fails your validator,
  suspect the validator's format coverage first — that scenario is exactly what the
  strict-validation opt-out flag exists for.
- **90-character cap** applies to the whole bech32 string, HRP included.
- **Silent network confusion:** a version byte or HRP check that only warns is equivalent
  to no check — reject.

## Reject-message examples (casual-user-readable)

- "Checksum mismatch — the address was mistyped. Re-copy it from the source."
- "Testnet address — this wallet expects a Bitcoin mainnet address (starts with `1`, `3`,
  or `bc1`)."
- "Mixed capitalization — bech32 addresses are lower-case; re-copy the address exactly."
- "Unknown address version — not a spendable Bitcoin mainnet address form."

## Pairs with

- `address-verification-core` — primitives and constants registry.
- `exchange-mcp-server-security` (burn/sample guard, funds-first), `exchange-mcp-server-testing` (vector and
  fuzz rules) — repository gates for any implementation of this procedure.
