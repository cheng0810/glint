@echo off
setlocal
cd /d "%~dp0"
set "LOCAL_ARGS="
if exist ".tools\rust\bin\cargo.exe" (
  set "PATH=%~dp0.tools\rust\bin;C:\msys64\mingw64\bin;%PATH%"
  set "CARGO_HOME=%~dp0.cargo-home"
  set "LOCAL_ARGS=--offline --config .tools/cargo-local.toml"
)
where cargo >nul 2>nul
if errorlevel 1 (
  echo Rust is missing. Install Rust and Windows C++ build tools first.
  exit /b 1
)
if /i "%~1"=="test" (
  cargo test --release %LOCAL_ARGS%
) else (
  cargo build --release %LOCAL_ARGS%
)
exit /b %errorlevel%
