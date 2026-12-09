param([switch]$Installer, [switch]$KeepVersion)
$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath $PSScriptRoot
try {
    # Hold this for the whole build so parallel packagers cannot change its identity.
    $buildLock = [IO.File]::Open((Join-Path $PSScriptRoot '.windows-build.lock'), 'OpenOrCreate', 'ReadWrite', 'None')
    & ./prepare-model.ps1
    & npm.cmd ci --ignore-scripts --no-audit --no-fund
    if ($LASTEXITCODE -ne 0) { throw 'Could not install the locked JavaScript dependencies.' }
    & node node_modules/esbuild/install.js
    if ($LASTEXITCODE -ne 0) { throw 'Could not prepare esbuild for Windows.' }
    $mode = if ($KeepVersion) { 'check' } else { 'next' }
    & node version.mjs $mode
    if ($LASTEXITCODE -ne 0) { throw 'Could not synchronize the Windows build version.' }
    & node node_modules/typescript/bin/tsc --noEmit
    if ($LASTEXITCODE -ne 0) { throw 'TypeScript checks failed.' }
    & node node_modules/vite/bin/vite.js build
    if ($LASTEXITCODE -ne 0) { throw 'Could not build the reader interface.' }
    if ($Installer) {
        # Keep local source and toolchain paths out of distributable binaries.
        $cargoDir = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
        $flags = @("--remap-path-prefix=$PSScriptRoot=/wire", "--remap-path-prefix=$cargoDir=/cargo", "--remap-path-prefix=$env:USERPROFILE=/user", '-C', 'link-arg=/PDBALTPATH:%_PDB%')
        $priorFlags = $env:CARGO_ENCODED_RUSTFLAGS
        if ($priorFlags) { $flags = @($priorFlags) + $flags }
        $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    }
    & cargo build --release --locked --manifest-path src-tauri/Cargo.toml --features custom-protocol
    if ($LASTEXITCODE -ne 0) { throw 'Could not compile the native reader.' }
    New-Item -ItemType Directory -Path windows -Force | Out-Null
    $targetRoot = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'src-tauri/target' }
    if ($Installer) {
        & node node_modules/@tauri-apps/cli/tauri.js bundle --ci --bundles nsis --features custom-protocol
        if ($LASTEXITCODE -ne 0) { throw 'Could not package the Windows installer.' }
        Get-ChildItem -LiteralPath (Join-Path $targetRoot 'release/bundle/nsis') -Filter '*-setup.exe'
        return
    }
    Copy-Item -LiteralPath (Join-Path $targetRoot 'release/smartai-wire.exe') -Destination 'windows/SmartAI Wire.exe' -Force
    Copy-Item -LiteralPath 'optional-packs' -Destination 'windows' -Recurse -Force
    Copy-Item -LiteralPath 'MODEL-LICENSE.txt' -Destination 'windows' -Force
    Get-Item -LiteralPath 'windows/SmartAI Wire.exe'
} finally {
    if ($buildLock) { $buildLock.Dispose() }
    if ($Installer -and (Test-Path variable:priorFlags)) { $env:CARGO_ENCODED_RUSTFLAGS = $priorFlags }
    Pop-Location
}
