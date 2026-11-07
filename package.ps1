param(
    [string]$IsccPath
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
function Get-Sha256([string]$Path) {
    $stream = [IO.File]::OpenRead($Path)
    $hasher = [Security.Cryptography.SHA256]::Create()
    try { return [BitConverter]::ToString($hasher.ComputeHash($stream)).Replace('-', '').ToLowerInvariant() }
    finally { $stream.Dispose(); $hasher.Dispose() }
}
Push-Location $PSScriptRoot
try {
    if (-not $IsccPath) {
        $candidates = @(
            "$PSScriptRoot\.tools\inno\ISCC.exe",
            "$env:LOCALAPPDATA\Programs\Inno Setup 7\ISCC.exe",
            "$env:ProgramFiles\Inno Setup 7\ISCC.exe",
            "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
        )
        $command = Get-Command ISCC.exe -ErrorAction SilentlyContinue
        if ($command) { $candidates += $command.Source }
        $IsccPath = $candidates | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Select-Object -First 1
    }
    if (-not $IsccPath -or -not (Test-Path -LiteralPath $IsccPath -PathType Leaf)) {
        throw 'Install Inno Setup 7 (https://jrsoftware.org/isdl.php), or pass -IsccPath C:\path\ISCC.exe.'
    }
    $IsccPath = (Resolve-Path -LiteralPath $IsccPath).Path
    $manifest = Get-Content -LiteralPath Cargo.toml -Raw
    $versionMatch = [regex]::Match($manifest, '(?m)^version\s*=\s*"(\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?)"')
    if (-not $versionMatch.Success) { throw 'Cannot read the package version from Cargo.toml.' }
    $version = $versionMatch.Groups[1].Value
    $numericVersion = $version.Split('-')[0]
    $scratch = Join-Path $PSScriptRoot ('.codex\tmp\package\' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $scratch -Force | Out-Null
    $report = Join-Path $scratch 'cargo-artifacts.jsonl'
    & "$PSScriptRoot\build.ps1" -Task build -ArtifactReport $report
    $artifacts = @(Get-Content -LiteralPath $report | ForEach-Object { ConvertFrom-Json $_ } |
        Where-Object { $_.reason -eq 'compiler-artifact' -and $_.target.name -eq 'glint' -and $_.executable })
    if ($artifacts.Count -ne 1) { throw 'Cargo did not report exactly one production executable.' }
    $exe = $artifacts[0].executable
    $bytes = [IO.File]::ReadAllBytes($exe)
    $peOffset = [BitConverter]::ToInt32($bytes, 0x3c)
    if ([BitConverter]::ToUInt32($bytes, $peOffset) -ne 0x4550 -or
        [BitConverter]::ToUInt16($bytes, $peOffset + 4) -ne 0x8664) {
        throw 'Packaging requires a Windows x64 executable.'
    }

    # Always stage into a fresh directory; stale release files cannot enter a package.
    $payloadName = "Glint-$version-windows-x64"
    $payload = Join-Path $scratch $payloadName
    $output = Join-Path $scratch 'output'
    New-Item -ItemType Directory -Force -Path $payload,$output | Out-Null
    Copy-Item -LiteralPath $exe -Destination $payload
    New-Item -ItemType Directory -Path "$payload\codecs" | Out-Null
    Copy-Item -LiteralPath "$PSScriptRoot\assets\codecs\heif" -Destination "$payload\codecs\heif" -Recurse
    Copy-Item -LiteralPath "$PSScriptRoot\packaging\READ-ME.txt" -Destination $payload
    Copy-Item -LiteralPath "$PSScriptRoot\LICENSE" -Destination "$payload\LICENSE.txt"
    & python "$PSScriptRoot\third_party_notices.py" --check
    if ($LASTEXITCODE -ne 0) { throw 'Third-party notices are out of date.' }
    Copy-Item -LiteralPath "$PSScriptRoot\packaging\THIRD-PARTY-NOTICES.txt" -Destination $payload
    New-Item -ItemType Directory -Path "$payload\native\heif" -Force | Out-Null
    Copy-Item -LiteralPath "$PSScriptRoot\native\heif\bridge.cpp" -Destination "$payload\native\heif"
    $files = @(Get-ChildItem -LiteralPath $payload -Recurse -File | Sort-Object FullName | ForEach-Object {
        [ordered]@{
            path = $_.FullName.Substring($payload.Length + 1).Replace('\', '/')
            sha256 = Get-Sha256 $_.FullName
        }
    })
    [ordered]@{ version = $version; architecture = 'x64'; files = $files } |
        ConvertTo-Json -Depth 5 | Set-Content -LiteralPath "$payload\package-manifest.json" -Encoding UTF8

    $portableName = "$payloadName-portable.zip"
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [IO.Compression.ZipFile]::CreateFromDirectory($payload, "$output\$portableName", [IO.Compression.CompressionLevel]::Optimal, $true)
    & $IsccPath '/Q' "/DPayloadDir=$payload" "/DOutputDir=$output" "/DAppVersion=$version" "/DNumericVersion=$numericVersion" "$PSScriptRoot\packaging\windows.iss"
    if ($LASTEXITCODE -ne 0) { throw 'Installer compilation failed.' }
    $setupName = "$payloadName-setup.exe"
    $sums = foreach ($name in @($portableName, $setupName)) {
        $hash = Get-Sha256 "$output\$name"
        "$hash  $name"
    }
    $sums | Set-Content -LiteralPath "$output\SHA256SUMS.txt" -Encoding ASCII
    $destination = Join-Path $PSScriptRoot "dist\$version"
    New-Item -ItemType Directory -Force -Path $destination | Out-Null
    foreach ($name in @($portableName, $setupName, 'SHA256SUMS.txt')) {
        Copy-Item -LiteralPath "$output\$name" -Destination "$destination\$name" -Force
    }
    Write-Host "Packages: $destination"
    Write-Host "Staging evidence: $scratch (disposable after 14 days)"
} finally {
    Pop-Location
}
