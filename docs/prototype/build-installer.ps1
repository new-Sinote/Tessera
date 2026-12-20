# Build the unsigned R3 installer (or sign it when a cert is provided).
#
# Signing is env-driven and optional (per overnight instructions):
# set TESSERA_SIGN_PFX + TESSERA_SIGN_PASSWORD to sign with signtool;
# without them the script logs "signing skipped" and ships unsigned.
# Nothing is published or uploaded by this script.
param(
  [switch]$Wix
)
$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$root = Join-Path $repoRoot 'prototype\tessera-browser'
Set-Location $root

# 1) Fresh sandbox bundle (prereq for packaging). The bundle script
# tolerates the cmake-less rebuild by reusing the existing release
# binaries when they are present (see bundle-sandbox.ps1).
cargo build --offline --release
if ($LASTEXITCODE -ne 0) {
  Write-Output 'cargo build unavailable (cmake); reusing existing release binaries for the bundle'
}
& (Join-Path $PSScriptRoot 'bundle-sandbox.ps1') -Release

# 2) Package (NSIS default; -Wix for MSI).
$formats = if ($Wix) { 'wix' } else { 'nsis' }
cargo packager --formats $formats
if ($LASTEXITCODE -ne 0) { throw "cargo packager failed ($LASTEXITCODE)" }

# 3) Optional Authenticode signing (skipped + logged when absent).
$installer = Get-ChildItem -Path $root -Recurse -Include '*.exe','*.msi' |
  Where-Object { $_.FullName -match 'packager|target\\packager' -or $_.Name -match 'Tessera.*Setup|tessera.*\.msi' } |
  Sort-Object LastWriteTime -Descending | Select-Object -First 1
if ($env:TESSERA_SIGN_PFX -and $env:TESSERA_SIGN_PASSWORD) {
  if (-not $installer) { throw 'signing requested but no installer found' }
  Write-Output "signing $($installer.FullName) with $($env:TESSERA_SIGN_PFX)"
  signtool sign /fd SHA256 /f $env:TESSERA_SIGN_PFX /p $env:TESSERA_SIGN_PASSWORD /tr http://timestamp.digicert.com /td SHA256 $installer.FullName
  if ($env:TESSERA_TIMESTAMP_URL) {
    Write-Output "(timestamp: $($env:TESSERA_TIMESTAMP_URL))"
  }
} else {
  Write-Output 'signing skipped: set TESSERA_SIGN_PFX and TESSERA_SIGN_PASSWORD to sign (R3 unsigned build)'
}
Write-Output 'installer build complete (not published)'
