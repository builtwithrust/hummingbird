# Size-oriented Windows x64 publish for Hummingbird (Tauri).
# Usage: pwsh ./scripts/publish-win-x64.ps1

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$app = Join-Path $root "tauri-app"
$srcTauri = Join-Path $app "src-tauri"
$outDir = Join-Path $root "dist"

Write-Host "Building Tauri release (no installer bundle)..."
Push-Location $app
try {
    if (-not (Test-Path "node_modules")) {
        npm install
    }
    npx tauri build --no-bundle
    if ($LASTEXITCODE -ne 0) { throw "tauri build failed (exit code $LASTEXITCODE)" }
} finally {
    Pop-Location
}

# Resolve Cargo target dir (supports CARGO_TARGET_DIR / sandbox overrides).
Push-Location $srcTauri
try {
    $targetDir = (cargo metadata --no-deps --format-version 1 | ConvertFrom-Json).target_directory
} finally {
    Pop-Location
}

$releaseDir = Join-Path $targetDir "release"
$exe = Get-ChildItem -Path $releaseDir -Filter "hummingbird.exe" -File -ErrorAction SilentlyContinue |
    Select-Object -First 1
if (-not $exe) {
    throw "hummingbird.exe not found under $releaseDir"
}

New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$dest = Join-Path $outDir "hummingbird.exe"
Copy-Item $exe.FullName $dest -Force

Write-Host ("Published {0} ({1:N2} MB)" -f $dest, ($exe.Length / 1MB))
