# Smoke test using the official MCP Inspector
# Requires: Node.js >= 18 (GUI mode only)
#
# Headless prompt smoke (Python 3 required):
# powershell -ExecutionPolicy Bypass -File scripts/mcp_inspector_test.ps1 -PromptSmoke [-SkipBuild]
param([switch]$PromptSmoke, [switch]$SkipBuild)

if ($PromptSmoke) {
    if (-not $SkipBuild) {
        Write-Host "=== Building release binary ==="
        cargo build --release
    }
    $py = Get-Command python -ErrorAction SilentlyContinue
    if (-not $py) { $py = Get-Command py -ErrorAction SilentlyContinue }
    if (-not $py) {
        Write-Error "python not found - use the WSL variant: bash scripts/mcp_inspector_test.sh --prompt-smoke"
        exit 1
    }
    & $py.Source (Join-Path $PSScriptRoot 'prompt_smoke.py') target\release\single-tenant-crypto-exchange-mcp-server.exe
    exit $LASTEXITCODE
}

Write-Host "=== Building release binary ==="
cargo build --release

Write-Host "=== Starting MCP Inspector against the server ==="
npx @modelcontextprotocol/inspector cargo run --release --bin single-tenant-crypto-exchange-mcp-server
