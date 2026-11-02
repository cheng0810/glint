param([switch]$Test)
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    $cargoArgs = @()
    if (Test-Path '.tools\rust\bin\cargo.exe') {
        $env:PATH = "$PSScriptRoot\.tools\rust\bin;C:\msys64\mingw64\bin;$env:PATH"
        $env:CARGO_HOME = "$PSScriptRoot\.cargo-home"
        $cargoArgs = @('--offline', '--config', '.tools/cargo-local.toml')
    }
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        throw 'Install Rust with rustup and the C++ build tools, then rerun build.ps1.'
    }
    if ($Test) { & cargo test @cargoArgs }
    else { & cargo build --release @cargoArgs }
    if ($LASTEXITCODE -ne 0) { throw 'Cargo build/test failed.' }
    if (-not $Test) { Write-Host "Ready: $PSScriptRoot\target\release\photo-viewer.exe" }
} finally { Pop-Location }
