param(
    [ValidateSet('build', 'test', 'check', 'gui-test', 'fmt-check')]
    [string]$Task = 'build',
    [switch]$Test,
    [string]$ArtifactReport
)
$ErrorActionPreference = 'Stop'
$originalPath = $env:PATH
$originalCargoHome = $env:CARGO_HOME
$originalRustFlags = $env:CARGO_ENCODED_RUSTFLAGS
Push-Location $PSScriptRoot
try {
    if ($Test) { $Task = 'test' }
    $cargoOptions = @('--locked')
    if (Test-Path '.tools\rust\bin\cargo.exe') {
        $env:PATH = "$PSScriptRoot\.tools\rust\bin;C:\msys64\mingw64\bin;$env:PATH"
        $env:CARGO_HOME = "$PSScriptRoot\.cargo-home"
        if (Test-Path '.tools\cargo-local.toml') {
            $cargoOptions += @('--offline', '--config', '.tools/cargo-local.toml')
        }
    }
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        throw 'Install Rust with rustup and the Windows C++ build tools, then rerun build.ps1.'
    }
    # Panic messages name source files. Keep this computer's folders out of them; the last match wins.
    $cargoFolder = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
    $rustFlags = @(if ($originalRustFlags) { $originalRustFlags -split [char]0x1f }
        elseif ($env:RUSTFLAGS) { -split $env:RUSTFLAGS })
    $rustFlags += "--remap-path-prefix=$PSScriptRoot=glint", "--remap-path-prefix=$cargoFolder=cargo"
    $env:CARGO_ENCODED_RUSTFLAGS = $rustFlags -join [char]0x1f
    switch ($Task) {
        'build' {
            if ($ArtifactReport) {
                & cargo build --release --bin glint --message-format=json-render-diagnostics @cargoOptions |
                    Set-Content -LiteralPath $ArtifactReport -Encoding UTF8
            } else {
                & cargo build --release --bin glint @cargoOptions
            }
        }
        'test' { & cargo test --release --lib @cargoOptions }
        'check' { & cargo check --lib --bins @cargoOptions }
        'fmt-check' {
            $sources = @(Get-ChildItem src -Recurse -Filter '*.rs' | ForEach-Object FullName)
            & rustfmt --check --edition 2024 build.rs @sources
        }
        'gui-test' {
            & cargo build --release --bin gui-tests --features self-test @cargoOptions
            if ($LASTEXITCODE -ne 0) { throw 'GUI test build failed.' }
            & python gui_test.py
        }
    }
    if ($LASTEXITCODE -ne 0) { throw "Task '$Task' failed with exit code $LASTEXITCODE." }
    if ($Task -eq 'build' -and -not $ArtifactReport) { Write-Host "Ready: $PSScriptRoot\target\release\glint.exe" }
} finally {
    $env:PATH = $originalPath
    $env:CARGO_HOME = $originalCargoHome
    $env:CARGO_ENCODED_RUSTFLAGS = $originalRustFlags
    Pop-Location
}
