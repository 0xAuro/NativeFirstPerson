#Requires -Version 5.1
<#
.SYNOPSIS
    Local preflight check for NativeFirstPerson (hygiene, formatting, Clippy, tests, cargo-deny).
.DESCRIPTION
    Runs the same checks enforced by CI in one fast command. Run before every commit.
#>
[CmdletBinding()]
param(
    [switch]$Fix
)

$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $repoRoot
try {
    function Invoke-Step {
        param(
            [string]$Name,
            [scriptblock]$Action
        )
        Write-Host "==> $Name" -ForegroundColor Cyan
        & $Action
        if ($LASTEXITCODE -ne 0) {
            throw "Step failed ($LASTEXITCODE): $Name"
        }
    }

    Invoke-Step 'Hygiene (no PII, disallowed references, process::abort, BOM, or control chars)' {
        $p1 = ('g' + 'ta[[:space:]_-]*(vi|6|v|5)|grand[[:space:]]+theft|rock' + 'star|take-two|vice[[:space:]_-]+city|leo' + 'nida|cyber' + 'leek')
        $p2 = '[A-Za-z]:\\Users\\|/Users/[A-Za-z0-9._-]+/|/home/[A-Za-z0-9._-]+/'
        $p3 = ('\b(larp' + 'city|larp' + '[-_](hle|game|loader|more|sandwich|slop|viking)|cnf[-_]' + 'larp|vod' + 'ka|cor' + 'oq|kelva' + 'roq|dar' + 'ner|hust' + 'ler2|bog' + 'dy|americas' + 'launcher|ana' + 'chronic|game_scarlett' + '_master)\b')
        $pattern = "($p1|$p2|$p3)"
        $matches = & git grep -inE $pattern -- ':!LICENSE' ':!assets/*' ':!.github/workflows/ci.yml' ':!scripts/check.ps1'
        if ($LASTEXITCODE -eq 0 -and $matches) {
            $matches | ForEach-Object { Write-Host $_ -ForegroundColor Red }
            $global:LASTEXITCODE = 1
            return
        }
        $abortMatches = & git grep -n 'process::abort' -- src/
        if ($LASTEXITCODE -eq 0 -and $abortMatches) {
            $abortMatches | ForEach-Object { Write-Host $_ -ForegroundColor Red }
            $global:LASTEXITCODE = 1
            return
        }
        $binExt = @(
            '.png', '.jpg', '.jpeg', '.gif', '.ico', '.webp',
            '.woff2', '.ttf', '.otf', '.zip', '.asi', '.dll', '.exe', '.pdb'
        )
        $badFiles = 0
        $tracked = & git ls-files
        foreach ($rel in $tracked) {
            if ([string]::IsNullOrEmpty($rel)) { continue }
            $ext = [System.IO.Path]::GetExtension($rel).ToLowerInvariant()
            if ($binExt -contains $ext) { continue }
            $full = Join-Path $repoRoot $rel
            if (-not (Test-Path -LiteralPath $full -PathType Leaf)) { continue }
            $bytes = [System.IO.File]::ReadAllBytes($full)
            if ($bytes.Length -ge 3 -and $bytes[0] -eq 0xEF -and $bytes[1] -eq 0xBB -and $bytes[2] -eq 0xBF) {
                Write-Host "UTF-8 BOM detected: $rel" -ForegroundColor Red
                $badFiles++
            }
            for ($i = 0; $i -lt $bytes.Length; $i++) {
                $b = $bytes[$i]
                if (($b -lt 0x20 -and $b -ne 0x09 -and $b -ne 0x0A -and $b -ne 0x0D) -or $b -eq 0x7F) {
                    Write-Host ("Disallowed ASCII control byte 0x{0:X2} at offset {1}: {2}" -f $b, $i, $rel) -ForegroundColor Red
                    $badFiles++
                    break
                }
                if ($b -eq 0xEF -and ($i + 2) -lt $bytes.Length -and $bytes[$i + 1] -eq 0xBF -and $bytes[$i + 2] -eq 0xBD) {
                    Write-Host ("Unicode replacement char U+FFFD at offset {0}: {1}" -f $i, $rel) -ForegroundColor Red
                    $badFiles++
                    break
                }
            }
        }
        if ($badFiles -gt 0) {
            $global:LASTEXITCODE = 1
            return
        }
        $global:LASTEXITCODE = 0
    }

    if ($Fix) {
        Invoke-Step 'cargo fmt --all' { cargo fmt --all }
    } else {
        Invoke-Step 'cargo fmt --all -- --check' { cargo fmt --all -- --check }
    }

    Invoke-Step 'cargo clippy --all-targets --locked -- -D warnings' {
        cargo clippy --all-targets --locked -- -D warnings
    }

    Invoke-Step 'cargo test --locked' {
        cargo test --locked
    }

    $py = Get-Command python -ErrorAction SilentlyContinue
    if (-not $py) {
        $py = Get-Command python3 -ErrorAction SilentlyContinue
    }
    if ($py) {
        Invoke-Step 'Python release script tests' {
            & $py.Source -B -m unittest discover -s .github/scripts -p "test_*.py"
        }
    } else {
        Write-Host '==> Python release script tests (skipped locally: python not installed; enforced in CI)' -ForegroundColor Yellow
    }

    if (Get-Command cargo-deny -ErrorAction SilentlyContinue) {
        Invoke-Step 'cargo deny check' { cargo deny check }
    } else {
        Write-Host '==> cargo deny check (skipped locally: cargo-deny not installed; enforced in CI)' -ForegroundColor Yellow
    }

    Write-Host 'All local checks passed.' -ForegroundColor Green
} finally {
    Pop-Location
}
