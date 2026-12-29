#!/bin/bash
# License analysis via the PRODUCTION dependency graph — the basis of the
# README License table and the method documented in CONTRIBUTING →
# "License-table verification".
# Supersedes the old cargo-license basis: cargo license (even with
# --avoid-dev-deps) is lock-scoped — it mixes in dev-only and orphaned
# lock entries (294 vs the 225 actually shipped) and cannot answer the
# compliance question.
# Usage: bash scripts/analyze_licenses.sh
# (Twin of analyze_licenses.ps1 — keep the two in sync.)

set -euo pipefail

production_licenses() {
 # $1 = label; remaining args forwarded to cargo (e.g. --manifest-path fuzz/Cargo.toml)
    local label="$1"; shift
    python3 - "$label" "$@" <<'PY'
import collections, json, re, subprocess, sys

label, extra = sys.argv[1], sys.argv[2:]

tree = subprocess.run(
    ["cargo", "tree", "--all-features", "-e", "normal", "--target", "all",
     "--prefix", "none", *extra],
    capture_output=True, text=True, check=True).stdout
names = {line.split()[0] for line in tree.splitlines() if " v" in line}

# --all-features on metadata too: default-resolve metadata silently drops
# deps that are only reachable under non-default features (observed:
# async-trait/sse-stream/tokio-stream under rmcp's all-features surface).
meta = json.loads(subprocess.run(
    ["cargo", "metadata", "--format-version", "1", "--all-features", *extra],
    capture_output=True, text=True, check=True).stdout)
license_of = {p["name"]: p.get("license") or "NO-LICENSE-FIELD"
              for p in meta["packages"]}
by_id = {p["id"]: p["name"] for p in meta["packages"]}
roots = {by_id[i] for i in meta["workspace_members"] if i in by_id}
names -= roots  # README's table counts dependencies only — not the root crate

def canonical(lic: str) -> str:
 # Fold dual-license spellings into one bucket (README convention):
 # "MIT/Apache-2.0", "Apache-2.0 / MIT", "MIT OR Apache-2.0" → "Apache-2.0 OR MIT".
 # \s*(?:OR|/)\s* tolerates unspaced slashes; case-sensitive, so
 # "LGPL-2.1-or-later" is never split on its embedded lowercase "or".
    if " AND " not in lic:
        return " OR ".join(sorted(set(re.split(r"\s*(?:OR|/)\s*", lic))))
    return lic

counts = collections.Counter(canonical(license_of.get(n, "NOT-IN-LOCK")) for n in names)
print(f"=== {label} ===")
print(f"Total crates: {len(names)}\n")
for lic, c in counts.most_common():
    print(f"{c:4d}  {lic}")
print()
PY
}

production_licenses "MAIN CRATE - production graph (shipped; README License basis)"
production_licenses "FUZZ CRATE - production graph (fuzz binaries link these)" --manifest-path fuzz/Cargo.toml
