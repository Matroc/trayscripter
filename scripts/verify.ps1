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
