$ErrorActionPreference = "Stop"

$repoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
Set-Location $repoRoot

Write-Host "==> Freezing Edge TTS sidecar..."
Push-Location "sidecar/edge-helper"
try {
    uv sync --frozen
    uv run pytest
    uv run python build_sidecar.py
} finally {
    Pop-Location
}

$sidecarExe = Join-Path $repoRoot "src-tauri/binaries/swichy-edge-helper-x86_64-pc-windows-msvc.exe"
if (-not (Test-Path $sidecarExe)) {
    throw "Expected Windows sidecar binary was not created at $sidecarExe"
}

Write-Host "==> Installing frontend dependencies..."
npm ci
npm test

Write-Host "==> Building Windows NSIS installer..."
npm run tauri -- build --bundles nsis

$releaseDir = if (Test-Path "target/release/swichy-tts.exe") { "target/release" } else { "src-tauri/target/release" }
$nsisDir = Join-Path $releaseDir "bundle/nsis"
$installer = Get-ChildItem -Path $nsisDir -Filter "*-setup.exe" | Select-Object -First 1
if (-not $installer) {
    throw "NSIS installer not found in $nsisDir"
}

$artifactsDir = Join-Path $repoRoot "release-artifacts"
New-Item -ItemType Directory -Force -Path $artifactsDir | Out-Null
Copy-Item $installer.FullName $artifactsDir -Force

$portableDir = Join-Path $repoRoot "dist-windows-portable"
if (Test-Path $portableDir) {
    Remove-Item -Recurse -Force $portableDir
}
New-Item -ItemType Directory -Force -Path $portableDir | Out-Null
Copy-Item (Join-Path $releaseDir "swichy-tts.exe") (Join-Path $portableDir "swichy-tts.exe")
Copy-Item $sidecarExe (Join-Path $portableDir "swichy-edge-helper.exe")

$zipPath = Join-Path $artifactsDir "SWICHY-TTS-windows-x64-portable.zip"
Compress-Archive -Path "$portableDir/*" -DestinationPath $zipPath -Force

Write-Host "==> Build complete:"
Write-Host "    Installer: $(Join-Path $artifactsDir $installer.Name)"
Write-Host "    Portable:  $zipPath"
