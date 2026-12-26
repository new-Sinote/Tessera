# Build the Tessera 0.1 NSIS installer from the sandbox bundle.
#
# Prereq: a fresh release bundle (scripts/bundle-sandbox.ps1 -Release)
# with the pinned Prism sidecar staged under
# prototype\tessera-gpui\target\bundled-release\prism\ (see
# assets/prism/README.md), plus NSIS makensis on PATH (or set
# $env:TESSERA_MAKENSIS to its full path).
#
# The installer is currently UNSIGNED (no code-signing cert is
# configured). Set TESSERA_SIGN_PFX + TESSERA_SIGN_PASSWORD to sign
# with signtool after NSIS produces the setup exe. Nothing is
# published or uploaded by this script.
param(
  [string]$BundleDir = '',
  [string]$OutDir = ''
)
$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if (-not $BundleDir) { $BundleDir = Join-Path $repoRoot 'prototype\tessera-gpui\target\bundled-release' }
if (-not $OutDir) { $OutDir = Join-Path $repoRoot 'dist' }
New-Item -ItemType Directory -Force $OutDir | Out-Null

# 1) Verify bundle prerequisites (fail loudly, never ship a partial app).
foreach ($f in 'tessera_gpui.exe', 'tessera_gpui.dll', 'libcef.dll',
               'prism\prism.exe', 'prism\prism-native-host.exe',
               'extensions\ublock-origin-lite\manifest.json') {
  if (!(Test-Path (Join-Path $BundleDir $f))) {
    throw "Bundle file missing: $f under $BundleDir (run scripts/bundle-sandbox.ps1 -Release and stage Prism first)"
  }
}

# 2) Locate makensis.
$makensis = $env:TESSERA_MAKENSIS
if (-not $makensis) {
  $cmd = Get-Command makensis -ErrorAction SilentlyContinue
  if ($cmd) { $makensis = $cmd.Source }
}
if (-not $makensis) {
  foreach ($candidate in @(
    "$env:TEMP\opencode\nsis\Bin\makensis.exe",
    "$env:ProgramFiles\NSIS\Bin\makensis.exe",
    "${env:ProgramFiles(x86)}\NSIS\Bin\makensis.exe"
  )) {
    if (Test-Path $candidate) { $makensis = $candidate; break }
  }
}
if (-not $makensis) { throw 'makensis not found: install NSIS 3.x (winget install NSIS.NSIS) or set TESSERA_MAKENSIS' }
Write-Output "makensis: $makensis"

# 3) Build the installer. The .nsi references the bundle by a
#    relative path from packaging/, so run it from there.
$nsi = Join-Path $repoRoot 'packaging\tessera.nsi'
Push-Location (Join-Path $repoRoot 'packaging')
try {
  & $makensis '/V2' $nsi
  if ($LASTEXITCODE -ne 0) { throw "makensis failed ($LASTEXITCODE)" }
} finally {
  Pop-Location
}
$installer = Join-Path $OutDir 'Tessera-0.1.0-setup.exe'
if (!(Test-Path $installer)) { throw "installer not produced at $installer" }
$size = [math]::Round(((Get-Item $installer).Length / 1MB), 1)
Write-Output "installer: $installer ($size MB)"

# 4) Optional Authenticode signing (skipped + logged when absent).
if ($env:TESSERA_SIGN_PFX -and $env:TESSERA_SIGN_PASSWORD) {
  Write-Output "signing $installer with $env:TESSERA_SIGN_PFX"
  signtool sign /fd SHA256 /f $env:TESSERA_SIGN_PFX /p $env:TESSERA_SIGN_PASSWORD /tr http://timestamp.digicert.com /td SHA256 $installer
  if ($LASTEXITCODE -ne 0) { throw "signtool failed ($LASTEXITCODE)" }
} else {
  Write-Output 'signing skipped: set TESSERA_SIGN_PFX and TESSERA_SIGN_PASSWORD to sign (0.1 unsigned build)'
}
Write-Output 'installer build complete (not published)'
