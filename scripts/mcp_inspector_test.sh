#!/bin/bash
# Smoke tests using the official MCP Inspector
# Requires: Node.js >= 18 (GUI mode only)
#
# Headless prompt smoke — no Node needed, Python 3 required:
# bash scripts/mcp_inspector_test.sh --prompt-smoke [--skip-build]
# Drives the stdio server over raw JSON-RPC, fetches prompts/get
# portfolio_review (default + include_trades=false), verifies the R3
# embedded-resource shape — or the degradation text shape when the upstream
# is unreachable/overridden (EXCHANGE_BASE_URL=… — both are successes) —
# and prints the latency delta vs the three sequential tool calls the embed
# replaces. Exit 0 = verified; 1 = unexpected shape.

set -e

if [ "${1:-}" = "--prompt-smoke" ]; then
    shift || true
    SKIP_BUILD=0
    for arg in "$@"; do
        [ "$arg" = "--skip-build" ] && SKIP_BUILD=1
    done
    if [ "$SKIP_BUILD" -eq 0 ]; then
        echo "=== Building release binary (pass --skip-build to reuse) ==="
        cargo build --release
    fi
    exec python3 "$(dirname "$0")/prompt_smoke.py" target/release/single-tenant-crypto-exchange-mcp-server
fi

echo "=== Building release binary ==="
cargo build --release

echo "=== Starting MCP Inspector against the server ==="
# This opens a browser UI where you can manually test tools
npx @modelcontextprotocol/inspector \
  cargo run --release --bin single-tenant-crypto-exchange-mcp-server
