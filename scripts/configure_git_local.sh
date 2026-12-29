#!/bin/sh
# Per-clone git configuration — the fifth line-ending layer (clone-local).
#
# Git never reads config from checked-in files (security by design), so the
# repo cannot enforce these; this script is the mechanism. Run once after
# cloning (WSL or Git Bash — both git binaries share .git/config when they
# share the working tree):
#
#   sh scripts/configure_git_local.sh
#
# Idempotent — safe to re-run. Everything is --local: no global settings are
# touched.
set -eu

say() { printf '  %-22s %s\n' "$1" "$2"; }

# 1. EOL policy belongs to .gitattributes, not to the git binary. A global
#    core.autocrlf=true (the Windows installer default) converts on checkout
#    and fights both the attributes AND a second git (WSL) sharing the tree —
#    the classic "every file modified" churn. Local false disables conversion
#    here; the attributes decide, everywhere, identically.
git config --local core.autocrlf false
say core.autocrlf=false "EOL policy = .gitattributes (not the binary)"

# 2. Belt under the attributes for attribute-less paths: LF checkouts.
git config --local core.eol lf
say core.eol=lf           "native checkout format = LF"

# 3. /mnt/c (drvfs) reports everything 0777 — WSL git would stage bogus
#    mode-change diffs on every status. Windows git sets this itself; WSL
#    clones need it explicitly.
git config --local core.filemode false
say core.filemode=false   "drvfs 0777 lie ignored (WSL side)"

# 4. Warn (never block) on irreversible CRLF round-trips — a tripwire, not a
#    gate; the CI line-endings job is the gate.
git config --local core.safecrlf warn
say core.safecrlf=warn    "irreversible-conversion warnings on"

echo "Local git configured. Global settings left untouched (they no longer"
echo "apply to this clone for EOL/mode handling)."