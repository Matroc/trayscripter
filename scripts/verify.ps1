# Everything the Windows CI job runs, plus a fresh release binary.
#
#   .\scripts\verify.cmd
#
# Windows PowerShell 5.1 has no `&&`, so the steps run one by one and the exit
# code is checked after each: the first failure stops the run.
#
# Neither Git's bash nor MSYS2 is expected on `PATH` (both are kept off it on
# purpose, so they cannot shadow Windows' own tools). They are located in the
# directories they install into, and only the page-test step sees them.
$ErrorActionPreference = "Stop"

function Assert-ExitCode([string]$step) {
    if ($LASTEXITCODE -ne 0) {
        throw "$step failed with exit code $LASTEXITCODE"
    }
}

function Invoke-Step([string]$name, [scriptblock]$body) {
    Write-Host "== $name"
    & $body
    Assert-ExitCode $name
}

# The first hit wins: `PATH` first, then the directories the tools install to.
function Find-Tool([string]$name, [string[]]$candidates) {
    $command = Get-Command $name -ErrorAction SilentlyContinue
    if ($command) { return $command.Source }
    foreach ($candidate in $candidates) {
        if (Test-Path -LiteralPath $candidate -PathType Leaf) { return $candidate }
    }
    return $null
}

$bash = Find-Tool "bash" @(
    "$env:SystemDrive\msys64\usr\bin\bash.exe",
    "$env:ProgramFiles\Git\bin\bash.exe",
    "$env:ProgramFiles\Git\usr\bin\bash.exe",
    "$env:SystemDrive\cygwin64\bin\bash.exe"
)
if (-not $bash) {
    throw "no bash found: install MSYS2 (C:\msys64) or Git for Windows; the page tests run scripts/test-page.sh"
}

# Optional: the page tests are platform-independent and CI runs them on Linux,
# so Windows only runs them when Node happens to be installed.
$node = Find-Tool "node" @("$env:ProgramFiles\nodejs\node.exe")

# The audit gate is its own CI job and reads only `Cargo.lock`, so a result here
# is the same as CI's: a vulnerability fails, an unmaintained or unsound crate is
# reported only.
#
# The step is optional here, unlike on Linux and macOS: `cargo install
# cargo-audit` builds aws-lc-sys, whose assembly step does not work on Windows
# ARM64 (lib.exe fails while archiving the ARM object files). The prebuilt
# x86_64 binary from the cargo-audit release runs on either architecture under
# emulation, and CI's Linux job is the gate, so a machine without the tool is
# told what to install instead of failing the run.
if (Get-Command cargo-audit -ErrorAction SilentlyContinue) {
    Invoke-Step "cargo audit"       { cargo audit }
} else {
    Write-Host "== cargo audit skipped (cargo-audit not installed)"
    Write-Host "   prebuilt: https://github.com/rustsec/cargo-audit/releases  (x86_64-pc-windows-msvc zip, runs on ARM64 under emulation)"
    Write-Host "   or:       cargo install cargo-audit --locked   (needs a working aws-lc-sys build)"
}
Invoke-Step "cargo fmt --check"     { cargo fmt --check }
Invoke-Step "cargo clippy"          { cargo clippy --all-targets -- -D warnings }
Invoke-Step "cargo test"            { cargo test }
if ($node) {
    Invoke-Step "page tests" {
        # `scripts/test-page.sh` calls `node`, so the step gets both tools on a
        # copy of `PATH`; the session's own `PATH` is put back afterwards.
        $savedPath = $env:PATH
        try {
            $env:PATH = "$(Split-Path -Parent $node);$(Split-Path -Parent $bash);$savedPath"
            & $bash scripts/test-page.sh
        } finally {
            $env:PATH = $savedPath
        }
    }
} else {
    Write-Host "== page tests skipped (no node); CI runs them on Linux"
}
Invoke-Step "cargo build --release" { cargo build --release }

Write-Host "== done: target\release\trayscripter.exe"
