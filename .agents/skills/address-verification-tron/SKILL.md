---
name: address-verification-tron
description: "TRON address verification: base58check with version 0x41, the 34-character T-form, hex 41-form rejection, burn-address policy note, EVM lineage. Use when validating, implementing, or reviewing TRON address handling. Keywords: tron, trx, trc20, T address, base58check, 0x41, hex address, burn address, checksum"
license: Apache-2.0
metadata:
  last-reviewed: 2026-12-20
---

# TRON Address Verification

Primitives: `address-verification-core` (base58check). Normative source: TRON
developer documentation (accounts and keys; address formats). Withdrawal rule: fail-closed
on checksum mismatch; the base58 `T`-form is the only accepted form.

## The address

A TRON address is 25 bytes: version byte `0x41` plus a 20-byte body (the body is the
Ethereum-style address, which is why dropping the `41` prefix maps a TRON address to its
EVM twin). Two encodings exist:

- **Base58 `T`-form (accepted):** 34 characters, `T` prefix, base58check with the Bitcoin
  alphabet — what wallets, explorers, and exchanges display and accept.
- **Hex `41`-form (rejected here):** 42 hexadecimal characters starting `41` (no `0x`),
  used in raw node APIs, plus a base64 form in some tooling. Exchanges take the base58
  form; accept anything else and the address may reach the API in a form the chain layer
  interprets differently — reject and ask for the `T`-form.

## Ordered validation procedure

1. **Prefix and length:** must start with `T` and be exactly 34 characters; otherwise
   reject "not a TRON mainnet address form".
2. **Alphabet:** every character must be in the base58 alphabet (no `0`, `O`, `I`, `l`);
   reject "contains an invalid character".
3. **Checksum (fail-closed):** decode per the core skill; the double-SHA-256 checksum must
   match. Mismatch rejects with "checksum mismatch — re-copy the address."
4. **Version byte:** the decoded payload's first byte must be `0x41` — reject any other
   version explicitly.
5. **Hex-form detection (before step 1):** input matching `41` plus 40 hex characters, or
   `0x` plus 40 hex characters, is the rejected hex form — respond "use the base58
   `T`-form address", never convert it yourself; the address goes to the API verbatim.

## Burn-address policy note

`T9yD14Nj9j7xAB4dbGeiX9h8unkKHxuWwb` is a **valid** address (its checksum verifies) that
exists to destroy funds — in hex it is `0x41` followed by twenty zero bytes (the all-zero
address, per the official TRON FAQ; Tronscan labels it "Black Hole Address"). Validation
cannot reject it — rejection is **policy**, handled by the burn-address guard (repository
`exchange-mcp-server-security` skill: hard-reject under the `EXCHANGE_ALLOW_BURN_ADDRESS` gate).
Keep validation and policy separate: the validator reports validity; the guard decides
acceptability.

The official FAQ documents a whole family of checksum-valid zero-prefix burn addresses —
additional guard candidates, same policy gate:

| Hex body | Base58 form |
|---|---|
| `…0000` (all zeros) | `T9yD14Nj9j7xAB4dbGeiX9h8unkKHxuWwb` |
| `…0001` | `T9yD14Nj9j7xAB4dbGeiX9h8unkKLxmGkn` |
| `…0002` | `T9yD14Nj9j7xAB4dbGeiX9h8unkKT76qbH` |
| `…dead` | `T9yD14Nj9j7xAB4dbGeiX9h8upfCg3PBbY` |

(Terminology caution from field research: the genesis "Blackhole *account*" that once
collected protocol fees is a different address, `TLsV52sRDL79HXGGm9yzwKibb6BeruhUzy`,
whose owner permission is keyed to the zero address. The guard list is policy — the FAQ
table above is the reference for zero-prefix forms.)

## Design disagreement, documented (hex form)

Prior art is genuinely split: at least one multi-chain validator library accepts the
hexadecimal form (`41…`, optionally `0x`-prefixed) alongside the base58 form. This family
rejects it for withdrawals. The disagreement is about **workflow, not validity** — the hex
form is a well-formed TRON address, and a validator embedded in a library that can
normalize encodings may legitimately accept it. The withdrawal layer rejects it because
addresses pass to the API exactly as typed — accepting a second encoding multiplies the
forms the exchange side must interpret.

## Official vectors

- `T9yD14Nj9j7xAB4dbGeiX9h8unkKHxuWwb` — checksum-valid burn address; `spec-verbatim`
  (TRON documentation and repository fixtures).
- Any single-character mutation of the burn address — checksum mismatch, invalid by
  definition (exercises the decode path without touching policy).
- TRON full-node `ValidateAddress` accepts base58check, 42-character hex starting `41`,
  and base64 — that acceptance is the node API's, not the withdrawal layer's; do not
  widen the withdrawal rules because the node is liberal. Additional round-trip vectors:
  take from the TRON documentation examples; `verify-before-use` in this draft.

## Pitfalls

- **Bitcoin-alphabet assumption is correct here** — TRON uses the Bitcoin base58 alphabet
  (unlike XRP). Do not "generalize" to a configurable alphabet.
- **Accepting the hex form "because the node does"** — the node API is liberal; the
  withdrawal layer is not. Reject it — a documented design decision (see the
  design-disagreement section above).
- **Confusing keccak lineage with keccak hashing need** — the address body relates to
  Ethereum's form, but base58check verification needs only double SHA-256; no keccak is
  involved in validating a `T`-form address.
- **Version-byte blindness** — a 34-character checksum-valid string with a non-`0x41`
  version byte is a different network's address; the version check is the network check.

## Reject-message examples (casual-user-readable)

- "Checksum mismatch — the address was mistyped. Re-copy it from the source."
- "Use the base58 address — TRON addresses for withdrawals start with `T` (34 characters),
  not the hexadecimal node form."
- "Wrong network version byte — this is not a TRON mainnet address."

## Pairs with

- `address-verification-core` — base58check mechanics and the constants registry.
- `exchange-mcp-server-security` (burn guard, funds-first), `exchange-mcp-server-testing` — repository gates
  for any implementation of this procedure.
