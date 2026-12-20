# Builds the Windows installer (NSIS) into dist\. Run from the app folder: ./packaging/build-installer.ps1
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path -Parent $PSScriptRoot)
if (-not (Get-Command cargo-packager -ErrorAction SilentlyContinue)) {
    Write-Host 'Installing cargo-packager (first time only)...'
    cargo install cargo-packager --locked
}
if (-not $env:DW_SIGN_THUMBPRINT) {
    Write-Warning 'DW_SIGN_THUMBPRINT is not set: this installer will NOT be signed. Do not distribute it.'
}
# Visual C++ builds: put the runtime inside the program, as Windows servers often lack it.
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = '-C target-feature=+crt-static'
$env:PATH = "$PSScriptRoot$([IO.Path]::PathSeparator)$env:PATH"
# NSIS ignores a failed uninstaller signature, so count what actually got signed.
$env:DW_SIGN_LOG = Join-Path ([IO.Path]::GetTempPath()) "dw-signed-$PID.log"
Remove-Item -LiteralPath $env:DW_SIGN_LOG -ErrorAction SilentlyContinue
cargo packager --release --formats nsis
if ($LASTEXITCODE) { throw "cargo packager failed ($LASTEXITCODE)" }
if ($env:DW_SIGN_THUMBPRINT) {
    $signed = @(Get-Content -LiteralPath $env:DW_SIGN_LOG -ErrorAction SilentlyContinue)
    Remove-Item -LiteralPath $env:DW_SIGN_LOG -ErrorAction SilentlyContinue
    if ($signed.Count -ne 3) { throw "Expected 3 signed files (program, uninstaller, installer), got $($signed.Count): $signed" }
    Write-Host "Signed: program, uninstaller and installer."
}
Write-Host "Done. The installer is in $(Join-Path (Get-Location) 'dist')"
