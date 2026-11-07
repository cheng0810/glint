param([string]$Toolchain = 'C:\msys64\mingw64\bin')
$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$scratch = Join-Path $repoRoot '.codex/tmp/rebuild-heif'
$sourceRoot = Join-Path $scratch 'source'
$prefix = Join-Path $scratch 'prefix'
$assets = Join-Path $repoRoot 'assets/codecs/heif'
$cmake = Join-Path $Toolchain 'cmake.exe'
$compiler = Join-Path $Toolchain 'g++.exe'
function Invoke-Tool([string]$Program, [string[]]$Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program failed with $LASTEXITCODE" }
}
$originalPath = $env:PATH
try {
    $runtime = Join-Path $Toolchain 'libwinpthread-1.dll'
    if ((Get-FileHash -LiteralPath $runtime -Algorithm SHA256).Hash -ne '0D0D8F2EAFF6B5F75E63D9721D5A0480B30E70792FE0D3A24D76FD3E61B05982') {
        throw 'This toolchain has a different winpthreads build. Update its source archive and notices first.'
    }
    $env:PATH = "$Toolchain;$env:PATH"
    New-Item -ItemType Directory -Force $sourceRoot | Out-Null
    $archives = @{
        'libde265-1.1.3.tar.gz' = '554228BD17788C99A7E63B37AB5634722190E6E2BF60C1DCB01CEF328E133905'
        'libheif-1.23.7.tar.gz' = 'F7483E818503EA6224C8863E4A56AC02C7089021A98472C811C12AA19FAF2475'
    }
    Push-Location $sourceRoot
    try {
        foreach ($name in $archives.Keys) {
            $archive = Join-Path $assets "source/$name"
            if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $archives[$name]) { throw "Source checksum mismatch for $name" }
            Invoke-Tool $cmake @('-E', 'tar', 'xf', $archive)
        }
    } finally { Pop-Location }
    $common = @('-G','Ninja','-DCMAKE_BUILD_TYPE=Release',"-DCMAKE_INSTALL_PREFIX=$prefix",'-DBUILD_SHARED_LIBS=ON','-DCMAKE_CXX_FLAGS=-static-libgcc -static-libstdc++','-DCMAKE_C_FLAGS=-static-libgcc')
    $de265Build = Join-Path $scratch 'build-de265'
    Invoke-Tool $cmake ($common + @('-S',(Join-Path $sourceRoot 'libde265-1.1.3'),'-B',$de265Build,'-DENABLE_DECODER=OFF','-DENABLE_ENCODER=OFF','-DENABLE_SDL=OFF','-DENABLE_AVX512=OFF'))
    Invoke-Tool $cmake @('--build',$de265Build,'--parallel','4')
    Invoke-Tool $cmake @('--install',$de265Build)
    $heifSource = Join-Path $sourceRoot 'libheif-1.23.7'
    $heifBuild = Join-Path $scratch 'build-heif'
    $disabled = @([regex]::Matches([IO.File]::ReadAllText((Join-Path $heifSource 'CMakeLists.txt')), '(?m)^plugin_option\((\w+)') | ForEach-Object {
        if ($_.Groups[1].Value -ne 'LIBDE265') { '-DWITH_' + $_.Groups[1].Value + '=OFF' }
    })
    Invoke-Tool $cmake ($common + $disabled + @('-S',$heifSource,'-B',$heifBuild,"-DCMAKE_PREFIX_PATH=$prefix","-DLIBDE265_INCLUDE_DIR=$prefix/include","-DLIBDE265_LIBRARY=$prefix/lib/libde265.dll.a",'-DENABLE_PLUGIN_LOADING=OFF','-DWITH_LIBDE265=ON','-DWITH_LIBSHARPYUV=OFF','-DWITH_EXAMPLES=OFF','-DWITH_GDK_PIXBUF=OFF','-DBUILD_TESTING=OFF','-DBUILD_DOCUMENTATION=OFF'))
    Invoke-Tool $cmake @('--build',$heifBuild,'--parallel','4')
    Invoke-Tool $cmake @('--install',$heifBuild)
    Invoke-Tool $compiler @('-std=c++17','-O2','-shared','-static-libgcc','-static-libstdc++',"-I$prefix/include",(Join-Path $PSScriptRoot 'bridge.cpp'),"-L$prefix/lib",'-lheif','-o',"$prefix/bin/photoviewer_heif.dll")
    foreach ($name in @('libheif.dll','libde265.dll','photoviewer_heif.dll')) {
        Copy-Item -LiteralPath (Join-Path $prefix "bin/$name") -Destination (Join-Path $assets $name)
    }
    Copy-Item -LiteralPath $runtime -Destination $assets
    Get-ChildItem -LiteralPath $assets -Filter '*.dll' | ForEach-Object { Invoke-Tool (Join-Path $Toolchain 'strip.exe') @('--strip-unneeded', $_.FullName) }
    Write-Host "Decoder rebuilt in $assets. Refresh its hashes and verify tests before committing."
} finally { $env:PATH = $originalPath }
