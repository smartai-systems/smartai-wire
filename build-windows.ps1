$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath $PSScriptRoot
try {
    & ./prepare-model.ps1
    & npm.cmd ci --ignore-scripts --no-audit --no-fund
    if ($LASTEXITCODE -ne 0) { throw 'Could not install the locked JavaScript dependencies.' }
    & node node_modules/esbuild/install.js
    if ($LASTEXITCODE -ne 0) { throw 'Could not prepare esbuild for Windows.' }
    & node node_modules/typescript/bin/tsc --noEmit
    if ($LASTEXITCODE -ne 0) { throw 'TypeScript checks failed.' }
    & node node_modules/vite/bin/vite.js build
    if ($LASTEXITCODE -ne 0) { throw 'Could not build the reader interface.' }
    & cargo build --release --locked --manifest-path src-tauri/Cargo.toml --features custom-protocol
    if ($LASTEXITCODE -ne 0) { throw 'Could not compile the native reader.' }
    New-Item -ItemType Directory -Path windows -Force | Out-Null
    $targetRoot = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'src-tauri/target' }
    Copy-Item -LiteralPath (Join-Path $targetRoot 'release/smartai-wire.exe') -Destination 'windows/SmartAI Wire.exe' -Force
    Copy-Item -LiteralPath 'optional-packs' -Destination 'windows' -Recurse -Force
    Copy-Item -LiteralPath 'MODEL-LICENSE.txt' -Destination 'windows' -Force
    Get-Item -LiteralPath 'windows/SmartAI Wire.exe'
} finally {
    Pop-Location
}
