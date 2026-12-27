# Assemble the CEF sandbox bundle (bootstrap.exe + client DLL +
# runtime) into target\bundled-<profile>, mirroring cef's
# bundle-cef-app copy_app step for Windows (runtime file set is the
# shipped subset; CREDITS.html/CMakeLists/libcef.lib from the dist
# are omitted as non-runtime). The upstream tool fails in this
# environment (it rebuilds the cef package and hits the cmake PATH
# issue), so we assemble its output layout by hand:
#   bootstrap.exe        -> tessera_gpui.exe
#   tessera_gpui.dll     <- cargo build --features sandbox --lib output
#   tessera_gpui.exe.manifest (from cef build_util)
#   CEF runtime files + locales copied beside them.
# Defaults bundle the shipping GPUI shell (`prototype\tessera-gpui`).
# The legacy reference crate still bundles via
# `-SourceRoot ..\tessera-browser -DllName tessera_browser.dll
#  -ExeName tessera_browser.exe`.
# Prereq: cargo build (debug) or cargo build --release, with the
# default `sandbox` feature on.
param(
  [switch]$Release,
  [string]$OutDir = '',
  # Client-DLL crate root (default: the GPUI shell crate).
  [string]$SourceRoot = '',
  [string]$DllName = 'tessera_gpui.dll',
  [string]$ExeName = 'tessera_gpui.exe'
)
$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$root = if ($SourceRoot) { (Resolve-Path $SourceRoot).Path } else { Join-Path $repoRoot 'prototype\tessera-gpui' }
$profile = if ($Release) { 'release' } else { 'debug' }
if (-not $OutDir) { $OutDir = Join-Path $root "target\bundled-$profile" }
$cefdist = Get-ChildItem (Join-Path $root "target\$profile\build\cef-dll-sys\*\out\cef_windows_x86_64") -Directory |
  Sort-Object LastWriteTime -Descending | Select-Object -First 1 -ExpandProperty FullName
if (-not $cefdist) { throw "CEF distribution not found under target\$profile\build\cef-dll-sys" }
New-Item -ItemType Directory -Force $OutDir | Out-Null
foreach ($f in 'libcef.dll', 'chrome_elf.dll', 'd3dcompiler_47.dll', 'dxcompiler.dll',
               'vk_swiftshader.dll', 'vulkan-1.dll', 'icudtl.dat', 'resources.pak',
               'chrome_100_percent.pak', 'chrome_200_percent.pak',
               'v8_context_snapshot.bin', 'vk_swiftshader_icd.json') {
  Copy-Item (Join-Path $cefdist $f) $OutDir -Force
}
Copy-Item (Join-Path $cefdist 'locales') $OutDir -Recurse -Force
# R2: ship third-party notices + licence beside the runtime.
# The notices file lives in the shared tessera-browser crate; fall back
# to it when bundling the GPUI shell from its own crate root.
$notices = Join-Path $root "THIRD_PARTY_NOTICES.txt"
if (-not (Test-Path $notices)) {
  $notices = Join-Path $repoRoot 'prototype\tessera-browser\THIRD_PARTY_NOTICES.txt'
}
if (Test-Path $notices) { Copy-Item $notices $OutDir -Force }
$licenseSrc = Join-Path $repoRoot 'LICENSE'
if (Test-Path $licenseSrc) { Copy-Item $licenseSrc $OutDir -Force }
# Bundled WebExtension (uBO Lite unpacked, GPL-3.0; see assets/extensions/README.md).
$extSrc = Join-Path $repoRoot 'assets\extensions\ublock-origin-lite'
if (Test-Path $extSrc) {
  $extDst = Join-Path $OutDir 'extensions\ublock-origin-lite'
  New-Item -ItemType Directory -Force $extDst | Out-Null
  Copy-Item (Join-Path $extSrc '*') $extDst -Recurse -Force
}
# Bundled Prism sidecar (MIT, pinned; see assets/prism/README.md).
# The two executables are staged beside the bundle by the release
# step that downloads and checksum-verifies the portable zip; this
# script only copies what is staged and fails loudly if absent.
$prismSrc = Join-Path $OutDir 'prism'
if (!(Test-Path (Join-Path $prismSrc 'prism-native-host.exe'))) {
  throw "Bundled Prism sidecar missing under $prismSrc (see assets/prism/README.md)"
}
Copy-Item (Join-Path $root "target\$profile\$DllName") $OutDir -Force
$pdbName = [System.IO.Path]::ChangeExtension($DllName, '.pdb')
Copy-Item (Join-Path $root "target\$profile\$pdbName") $OutDir -Force -ErrorAction SilentlyContinue
# Direct bootstrap patch: copy CEF's bootstrap.exe to a staging file,
# replace its icon resources with Tessera's, then install it as the
# bundle EXE. The CEF distribution original is never modified.
$bootstrapSrc = Join-Path $cefdist 'bootstrap.exe'
$bootstrapStaged = Join-Path $OutDir 'bootstrap-tessera.exe'
Copy-Item $bootstrapSrc $bootstrapStaged -Force
$appIco = Join-Path $repoRoot 'assets\app.ico'
$rcedit = $env:TESSERA_RCEDIT
if (-not $rcedit -or !(Test-Path $rcedit)) {
  foreach ($candidate in @(
    (Get-Command rcedit-x64 -ErrorAction SilentlyContinue).Source,
    (Get-Command rcedit -ErrorAction SilentlyContinue).Source,
    "$env:TEMP\opencode\rcedit-x64.exe"
  )) {
    if ($candidate -and (Test-Path $candidate)) { $rcedit = $candidate; break }
  }
}
if ($rcedit -and (Test-Path $rcedit) -and (Test-Path $appIco)) {
  & $rcedit $bootstrapStaged --set-icon $appIco
  if ($LASTEXITCODE -ne 0) { throw "rcedit icon patch failed ($LASTEXITCODE)" }
  Write-Output 'bootstrap exe icon: Tessera (direct rcedit patch before rename)'
} else {
  Write-Output 'WARNING: rcedit not found; bundle exe keeps the CEF icon (set TESSERA_RCEDIT or install rcedit-x64)'
}
Copy-Item $bootstrapStaged (Join-Path $OutDir $ExeName) -Force
Remove-Item $bootstrapStaged -Force
$manifestSrc = Get-ChildItem (Join-Path $env:USERPROFILE '.cargo\registry\src') -Recurse -Depth 6 -Filter 'cef-app.exe.manifest' -ErrorAction SilentlyContinue |
  Select-Object -First 1 -ExpandProperty FullName
if ($manifestSrc) {
  Copy-Item $manifestSrc (Join-Path $OutDir "$ExeName.manifest") -Force
}
Write-Output "bundled -> $OutDir"
Write-Output "launch: $(Join-Path $OutDir $ExeName) --engine=cef"
