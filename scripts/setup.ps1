$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

# Ensure standard Rust install directory is on PATH.
if (Test-Path "$env:USERPROFILE\.cargo\bin") {
    $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
}

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Host ""
    Write-Host "Rust is required for the one-time build, but it was not found." -ForegroundColor Yellow
    Write-Host "1. Download and run the installer from: https://rustup.rs" -ForegroundColor Cyan
    Write-Host "2. Re-run setup.bat after installing Rust." -ForegroundColor Cyan
    Write-Host ""
    exit 1
}

Write-Host "[1/4] Checking WebAssembly plugin support..." -ForegroundColor Cyan
$installedTargets = & rustup target list --installed
if (-not ($installedTargets -contains "wasm32-unknown-unknown")) {
    & rustup target add wasm32-unknown-unknown
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

Write-Host "[2/4] Building Digital Alchemy engine & plugins (first build takes ~1-2 minutes)..." -ForegroundColor Cyan
& cargo build --release -p da-cli -p da-ffi
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
& cargo build --release -p da-gen-plant -p da-gen-skyscraper --target wasm32-unknown-unknown
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

if ((Test-Path "editor\package.json") -and (Get-Command npm -ErrorAction SilentlyContinue)) {
    Write-Host "[2b/4] Building React/Vite Visual Node Editor bundle..." -ForegroundColor Cyan
    Push-Location "editor"
    try {
        if (-not (Test-Path "node_modules")) {
            & npm install --no-audit --no-fund
            if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        }
        & npm run build
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    } finally {
        Pop-Location
    }
}

Write-Host "[3/4] Packaging ready-to-use dist/ folder and host bridges..." -ForegroundColor Cyan
$Dist = Join-Path $Root "dist"
$DistPlantPlugin = Join-Path $Dist "plugins\plant.dapkg"
$DistSkyscraperPlugin = Join-Path $Dist "plugins\skyscraper.dapkg"
New-Item -ItemType Directory -Force -Path $Dist, $DistPlantPlugin, $DistSkyscraperPlugin | Out-Null

$DistExe = Join-Path $Dist "da.exe"
try {
    Copy-Item -Force "target\release\da.exe" $DistExe
} catch {
    Write-Host ""
    Write-Host "Digital Alchemy (dist\da.exe) is currently running." -ForegroundColor Yellow
    Write-Host "Please close the running Digital Alchemy window and re-run setup.bat." -ForegroundColor Cyan
    Write-Host ""
    exit 1
}
Copy-Item -Force "target\release\da_ffi.dll" (Join-Path $Dist "da_ffi.dll")
Copy-Item -Force "target\wasm32-unknown-unknown\release\da_gen_plant.wasm" (Join-Path $DistPlantPlugin "plugin.wasm")
Copy-Item -Force "target\wasm32-unknown-unknown\release\da_gen_skyscraper.wasm" (Join-Path $DistSkyscraperPlugin "plugin.wasm")

# Bundle DLL + WASM plugins into the Blender addon & Unity UPM package automatically.
$BlenderBin = Join-Path $Root "bridges\blender\da_blender\bin"
$BlenderPlantPlugin = Join-Path $Root "bridges\blender\da_blender\plugins\plant.dapkg"
$BlenderSkyscraperPlugin = Join-Path $Root "bridges\blender\da_blender\plugins\skyscraper.dapkg"
New-Item -ItemType Directory -Force -Path $BlenderBin, $BlenderPlantPlugin, $BlenderSkyscraperPlugin | Out-Null
Copy-Item -Force "target\release\da_ffi.dll" (Join-Path $BlenderBin "da_ffi.dll")
Copy-Item -Force "target\wasm32-unknown-unknown\release\da_gen_plant.wasm" (Join-Path $BlenderPlantPlugin "plugin.wasm")
Copy-Item -Force "target\wasm32-unknown-unknown\release\da_gen_skyscraper.wasm" (Join-Path $BlenderSkyscraperPlugin "plugin.wasm")

$UnityWinBin = Join-Path $Root "bridges\unity\Plugins\Windows\x86_64"
New-Item -ItemType Directory -Force -Path $UnityWinBin | Out-Null
Copy-Item -Force "target\release\da_ffi.dll" (Join-Path $UnityWinBin "da_ffi.dll")

Write-Host "[4/4] Creating one-click Blender Add-on zip (dist/digital_alchemy_blender_addon.zip)..." -ForegroundColor Cyan
$BlenderZip = Join-Path $Dist "digital_alchemy_blender_addon.zip"
if (Test-Path $BlenderZip) { Remove-Item -Force $BlenderZip }
Compress-Archive -Path (Join-Path $Root "bridges\blender\da_blender") -DestinationPath $BlenderZip

Write-Host ""
Write-Host "All set!" -ForegroundColor Green
Write-Host "  - Digital Alchemy Studio & Server  : Double-click Launch-Digital-Alchemy.bat"
Write-Host "  - Blender Add-on (ready to install): dist\digital_alchemy_blender_addon.zip"
Write-Host "  - Unity Package                    : bridges\unity\package.json"
Write-Host "  - Daz Studio Script                : bridges\daz\DA_Studio.dsa"
Write-Host "  - Poser Script                     : bridges\poser\DA_Generator.py"
