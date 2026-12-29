---
name: address-verification-evm
description: "EVM address verification for Ethereum and BNB Smart Chain: 0x + 40 hex form, EIP-55 mixed-case checksum over keccak-256, uniform-case semantics, BSC/chain-id notes, Beacon Chain shutdown. Use when validating, implementing, or reviewing EVM address handling. Keywords: ethereum, evm, bsc, bnb, EIP-55, checksum, keccak, hex address, eth, smart chain, beacon chain"
license: Apache-2.0
metadata:
  last-reviewed: 2026-12-20
---

# EVM Address Verification (Ethereum, BNB Smart Chain)

Primitives: `address-verification-core` (keccak-256, the SHA-3 padding trap).
Normative source: EIP-55 (eips.ethereum.org/EIPS/eip-55). Withdrawal rule: fail-closed on a
checksum mismatch.

## One format, many chains

`0x` followed by exactly 40 hexadecimal characters (42 with the prefix). Ethereum, BNB
Smart Chain (BSC, chain id 56), and every other EVM chain share this single address form —
the chain lives in the transaction, not in the address. One validator serves all EVM rails.

## How the checksum really works (the nuance the "uniform case" shortcut hides)

The case pattern of every letter is the checksum: lowercase encodes a hash nibble below 8,
uppercase encodes a nibble of 8 or more. Two consequences most summaries get wrong:

- **All-lowercase input** is consistent with an address whose letter nibbles are all below
  8 — it may be the correct checksummed form, or an unchecksummed copy. The ecosystem
  convention (viem's `isAddress`, SIWE) treats it as carrying **no verifiable checksum**
  and accepts it.
- **All-uppercase input** is *not* checksum-free: uppercase letters assert nibbles ≥ 8,
  so a checksum evaluator can and should verify it. viem's strict mode (the default)
  checksum-checks all-uppercase strings and rejects mismatches; EIP-55's own test set
  includes two legitimately all-uppercase addresses, which pass because their nibbles
  happen to demand uppercase everywhere.

## Ordered validation procedure

1. **Prefix:** must start with `0x` (a bare 40-hex form is accepted by some tooling, but
   the exchange form carries the prefix — reject without it, stating the expected form).
2. **Charset and length:** the remaining 40 characters must all be hexadecimal
   (`0-9`, `a-f`, `A-F`); anything else rejects with "not a hexadecimal address".
3. **All-lowercase body:** accept — no checksum information to verify (ecosystem
   convention; viem and SIWE both skip the check here).
4. **Mixed-case or all-uppercase body:** evaluate EIP-55 — hash the lowercase body with
   keccak-256; every letter's case must match its hash nibble (uppercase iff nibble ≥ 8).
   Any deviation rejects with "EIP-55 checksum mismatch — re-copy the address."
5. Never propose or apply a correction; reject and let the user re-copy.

## Official vectors (EIP-55 test set, copied from the specification)

All-uppercase (`spec-verbatim`):

- `0x52908400098527886E0F7030069857D2E4169EE7`
- `0x8617E340B3D01FA5F11F306F4090FD50E238070D`

All-lowercase (`spec-verbatim`):

- `0xde709f2102306220921060314715629080e2fb77`
- `0x27b1fdb04752bbc536007a920d24acb045561c26`

Mixed-case (`spec-verbatim`):

- `0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed`
- `0xfB6916095ca1df60bB79Ce92cE3Ea74c37c5d359`
- `0xdbF03B407c01E7cD3CBea99509d93f8DDDC8C6FB`
- `0xD1220A0cf47c7B9Be7A2E6BA89F429762e7b9aDb`

Negative tests to author from these: a single-character case mutation of any mixed-case
vector (must reject), and the all-uppercase form of a mixed-case vector whose checksummed
form is not all-uppercase (must reject under step 4).

Hash self-check before trusting any keccak implementation:
`keccak256("") = c5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470`
(web-verified; an earlier transcription here ended `…456` — the implementation's
test pin caught it).

## Prior art (checked 2026-12-20)

- **viem `isAddress`**: strict mode on by default — mixed-case and all-uppercase must
  match the checksum; all-lowercase skips the check; `{ strict: false }` is the documented
  opt-out. The same strict-default-with-documented-opt-out shape the withdrawal layer uses
  for its validation flags. (Its sibling `getAddress` *normalizes without validating* —
  returns the checksummed form of any casing; don't reach for it when a validity check is
  meant.)
- **SIWE**: accepts uniform-case addresses and reports "address is not EIP-55
  checksummed" through a warnings array (documented in the TypeScript library's
  parsing behavior) — the advisory-not-rejection precedent.
- **Chain-aware checksum (EIP-1191)**: opt-in per chain (Rootstock, chain ids 30/31);
  BSC never opted in — standard EIP-55 is correct for BSC.

## Chain-specific notes

- **BNB Smart Chain:** same form, same EIP-55. Standard EIP-55 is what wallets use on BSC;
  do not implement EIP-1191 here.
- **BNB Beacon Chain is dead:** `bnb1…` (BEP-2) addresses stopped processing when the
  Beacon Chain halted on December 3, 2024 (BC Fusion). A `bnb1…` string is not a near-miss
  EVM address; reject it with the explanation that BNB now uses BSC's `0x` addresses.
- **Black-hole addresses:** `0x000…000` is a real, valid, checksum-unverifiable address
  that burns funds by construction; exchange policy may hard-reject it (see the burn-guard
  rule in `exchange-mcp-server-security`) — that is policy, not validation.
- **Checksum-valid ≠ correct destination:** EIP-55 protects against transmission typos,
  not against pasting a different person's address. Confirmation UI duties stay with the
  exchange flow.

## Pitfalls

- **SHA-3 instead of keccak** — different padding, different digest, silently wrong
  checksums (see the core skill's SHA-3 trap).
- **Hashing the `0x` prefix or the mixed-case form** — EIP-55 hashes the lowercase body
  only.
- **Treating all-uppercase as checksum-free** — uppercase letters assert nibbles ≥ 8;
  the mainstream strict behavior checksum-checks them. Accepting any uppercase string
  unconditionally defeats most of the checksum's value.
- **Case-insensitive acceptance of mixed-case addresses** — accepting a mixed-case address
  without evaluating EIP-55 defeats the entire checksum.
- **"Fixing" the case of a failing address** — the case is the checksum; if it fails,
  the bytes were mistyped. Reject and re-copy.

## Reject-message examples (casual-user-readable)

- "EIP-55 checksum mismatch — the address was mistyped. Re-copy it from the source."
- "Not a valid EVM address — expected `0x` followed by 40 hexadecimal characters."
- "BNB Beacon Chain (BEP-2) addresses (`bnb1…`) are retired; BNB uses BSC `0x` addresses."

## Pairs with

- `address-verification-core` — keccak-256 mechanics and the constants registry.
- `exchange-mcp-server-security` (burn/sample guard), `exchange-mcp-server-testing` — repository gates for any
  implementation of this procedure.
