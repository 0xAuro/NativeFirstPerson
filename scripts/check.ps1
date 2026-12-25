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

    Invoke-Step 'Hygiene (no PII or disallowed title references)' {
        $p1 = ('g' + 'ta[[:space:]_-]*(vi|6|v)|grand[[:space:]]+theft|rock' + 'star|take-two|vice[[:space:]_-]+city|leo' + 'nida|cyber' + 'leek')
        $p2 = '[A-Za-z]:\\Users\\|/Users/[A-Za-z0-9._-]+/'
        $pattern = "($p1|$p2)"
        $matches = & git grep -inE $pattern -- ':!LICENSE' ':!assets/*' ':!.github/workflows/ci.yml' ':!scripts/check.ps1'
        if ($LASTEXITCODE -eq 0 -and $matches) {
            $matches | ForEach-Object { Write-Host $_ -ForegroundColor Red }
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

    if (Get-Command cargo-deny -ErrorAction SilentlyContinue) {
        Invoke-Step 'cargo deny check' { cargo deny check }
    } else {
        Write-Host '==> cargo deny check (skipped locally: cargo-deny not installed; enforced in CI)' -ForegroundColor Yellow
    }

    Write-Host 'All local checks passed.' -ForegroundColor Green
} finally {
    Pop-Location
}
