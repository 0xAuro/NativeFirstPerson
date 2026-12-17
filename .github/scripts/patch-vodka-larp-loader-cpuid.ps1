# vodka tag v0.7.6 (larp-loader) calls std::arch::x86_64::__cpuid without unsafe.
# Rust 1.88 rejects that (E0133). The larp-* crates declare rust-version = "1.88",
# so release CI must stay on 1.88 and patch the cached git dependency after fetch.
# Idempotent: safe to re-run if __cpuid calls are already wrapped in unsafe { }.

$ErrorActionPreference = 'Stop'

$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$checkoutsRoot = Join-Path $cargoHome 'git\checkouts'
if (-not (Test-Path -LiteralPath $checkoutsRoot)) {
    throw "Missing $checkoutsRoot — run cargo fetch --locked before this script."
}

$targets = Get-ChildItem -Path $checkoutsRoot -Recurse -File -Filter 'console_insn.rs' |
    Where-Object { $_.FullName -replace '/', '\' -match '\\larp-loader\\src\\console_insn\.rs$' }

if (-not $targets) {
    throw "No larp-loader/src/console_insn.rs under $checkoutsRoot"
}

$replacements = @(
    @{
        From = 'let max_ext = std::arch::x86_64::__cpuid(0x8000_0000).eax;'
        To   = 'let max_ext = unsafe { std::arch::x86_64::__cpuid(0x8000_0000) }.eax;'
    },
    @{
        From = 'let ext = std::arch::x86_64::__cpuid(0x8000_0008);'
        To   = 'let ext = unsafe { std::arch::x86_64::__cpuid(0x8000_0008) };'
    }
)

foreach ($file in $targets) {
    $text = [System.IO.File]::ReadAllText($file.FullName)
    $original = $text
    foreach ($r in $replacements) {
        $text = $text.Replace($r.From, $r.To)
    }

    if ($text -eq $original) {
        if ($text -match 'unsafe \{ std::arch::x86_64::__cpuid') {
            Write-Host "Already patched: $($file.FullName)"
            continue
        }
        throw "Expected unpatched __cpuid calls in $($file.FullName) but found neither patch nor unsafe wraps."
    }

    [System.IO.File]::WriteAllText($file.FullName, $text)
    Write-Host "Patched: $($file.FullName)"
}