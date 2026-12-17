# Builds the release, runs the tests, and creates the installer in dist\.
# Needs Rust (stable-x86_64-pc-windows-gnu) and Inno Setup 6.6 or later.
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

cargo build --workspace --release
if ($LASTEXITCODE) { throw "build failed" }
cargo test --workspace --release -- --test-threads=1
if ($LASTEXITCODE) { throw "tests failed" }

$iscc = "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe" |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw "Inno Setup 6 not found: https://jrsoftware.org/isdl.php" }
& $iscc /Qp installer\invisibar.iss
if ($LASTEXITCODE) { throw "installer failed" }
Get-ChildItem dist\*.exe | Select-Object Name, Length
