# License analysis via the PRODUCTION dependency graph — the basis of the
# README License table and the method documented in CONTRIBUTING →
# "License-table verification".
# Supersedes the old cargo-license basis: cargo license (even with
# --avoid-dev-deps) is lock-scoped — it mixes in dev-only and orphaned
# lock entries (294 vs the 225 actually shipped) and cannot answer the
# compliance question.
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File scripts/analyze_licenses.ps1
# (Twin of analyze_licenses.sh — keep the two in sync.)

function Get-ProductionLicenses {
    param([string]$Label, [string[]]$CargoArgs = @())

    Write-Host "=== $Label ===" -ForegroundColor Cyan
    $tree = & cargo tree --all-features -e normal --target all --prefix none @CargoArgs 2>$null
    $names = $tree |
        Where-Object { $_ -match '^\S+ v\d' } |
        ForEach-Object { ($_ -split ' ')[0] } |
        Sort-Object -Unique

 # --all-features on metadata too: default-resolve metadata silently drops
 # deps only reachable under non-default features (async-trait et al.).
    $metaJson = & cargo metadata --format-version 1 --all-features @CargoArgs | ConvertFrom-Json
    $licenseOf = @{}
    foreach ($p in $metaJson.packages) {
        $licenseOf[$p.name] = if ($p.license) { $p.license } else { 'NO-LICENSE-FIELD' }
    }
 # README's table counts dependencies only — exclude the workspace root(s).
    $rootIds = @($metaJson.workspace_members)
    $rootNames = @($metaJson.packages | Where-Object { $rootIds -contains $_.id } | ForEach-Object { $_.name })
    $names = @($names | Where-Object { $rootNames -notcontains $_ })

    function ConvertTo-CanonicalLicense([string]$Lic) {
 # -csplit: CASE-SENSITIVE split (plain -split is case-insensitive and
 # would shatter "LGPL-2.1-or-later" on its embedded lowercase "or").
 # '\s*(?:OR|/)\s*' tolerates unspaced slashes (MIT/Apache-2.0).
        if ($Lic -notmatch ' AND ') {
            $parts = $Lic -csplit '\s*(?:OR|/)\s*' | Sort-Object -Unique
            return ($parts -join ' OR ')
        }
        return $Lic
    }
    $groups = $names | Group-Object { ConvertTo-CanonicalLicense $licenseOf[$_] } | Sort-Object Count -Descending
    Write-Host "Total crates: $($names.Count)"
    Write-Host ""
    foreach ($g in $groups) {
        Write-Host ("{0,4}  {1}" -f $g.Count, $g.Name)
    }
    Write-Host ""
}

Get-ProductionLicenses "MAIN CRATE - production graph (shipped; README License basis)"
Get-ProductionLicenses "FUZZ CRATE - production graph (fuzz binaries link these)" @("--manifest-path", "fuzz/Cargo.toml")
