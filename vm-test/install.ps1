$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_OS -ne 'Windows' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'This setup test requires a disposable GitHub-hosted Windows VM.'
}
$tag=$env:WIRE_RELEASE_TAG
if ($tag -cnotmatch '^v\d+\.\d+\.\d+-alpha\.\d+(?:\+\d+)?\z') {throw 'Enter the full published alpha tag, for example v0.1.0-alpha.9+4.'}
$release=gh release view $tag --repo $env:GITHUB_REPOSITORY --json tagName,isDraft,isPrerelease,assets | ConvertFrom-Json
if ($LASTEXITCODE -or $release.tagName -cne $tag -or $release.isDraft -or !$release.isPrerelease) {throw "No published alpha prerelease for $tag."}
$installers=@($release.assets | Where-Object { $_.name -match '^SmartAI-Wire-[\w.+-]+-windows-x64-setup\.exe$' })
if ($installers.Count -ne 1 -or 'SHA256SUMS.txt' -cnotin $release.assets.name) {throw 'Expected one Windows x64 installer and SHA256SUMS.txt in the selected release.'}
$asset=$installers[0]
$download=New-Item -ItemType Directory -Path (Join-Path $env:RUNNER_TEMP 'wire-release-assets')
gh release download $tag --repo $env:GITHUB_REPOSITORY --pattern $asset.name --pattern SHA256SUMS.txt --dir $download.FullName
if ($LASTEXITCODE) {throw "Could not download the installer and checksum from $tag."}
$setup=Join-Path $download.FullName $asset.name
$pattern='^(?<sum>[0-9a-fA-F]{64})\s+\*?'+[regex]::Escape($asset.name)+'$'
$entries=@(Select-String -LiteralPath (Join-Path $download.FullName 'SHA256SUMS.txt') -Pattern $pattern -CaseSensitive)
$hash=(Get-FileHash -LiteralPath $setup -Algorithm SHA256).Hash.ToLowerInvariant()
if ($entries.Count -ne 1 -or $entries[0].Matches[0].Groups['sum'].Value -ne $hash -or $asset.digest -ne "sha256:$hash") {throw 'Published installer checksum mismatch.'}
"Verified $tag / $($asset.name) SHA-256 $hash"
$runtimeId = '{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
$registry = @("HKLM:/SOFTWARE/WOW6432Node/Microsoft/EdgeUpdate/Clients/$runtimeId", "HKLM:/SOFTWARE/Microsoft/EdgeUpdate/Clients/$runtimeId", "HKCU:/SOFTWARE/Microsoft/EdgeUpdate/Clients/$runtimeId")
$runtimeRoots = @("${env:ProgramFiles(x86)}/Microsoft/EdgeWebView/Application", "$env:ProgramFiles/Microsoft/EdgeWebView/Application", "$env:LOCALAPPDATA/Microsoft/EdgeWebView/Application")
function RuntimeState {
    $versions = @($registry | ForEach-Object {(Get-ItemProperty -LiteralPath $_ -Name pv -ErrorAction SilentlyContinue).pv} | Where-Object {$_ -and $_ -ne '0.0.0.0'})
    $binaries = @($runtimeRoots | ForEach-Object { Get-ChildItem -LiteralPath $_ -Recurse -File -Filter msedgewebview2.exe -ErrorAction SilentlyContinue })
    [pscustomobject]@{Versions=$versions; Binaries=$binaries}
}
$os=Get-CimInstance Win32_OperatingSystem
"Guest: $($os.Caption), build $($os.BuildNumber), $($os.OSArchitecture); runner image $env:ImageVersion"
$state=RuntimeState
"Image before preparation: versions [$($state.Versions -join ', ')], runtime binaries $($state.Binaries.Count)"
foreach ($binary in $state.Binaries) {
    $uninstaller=Join-Path $binary.Directory.FullName 'Installer/setup.exe'
    $signature=Get-AuthenticodeSignature -LiteralPath $uninstaller
    if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'Microsoft Corporation') {throw 'Cannot verify the runtime uninstaller.'}
    $argsList=@('--uninstall','--msedgewebview','--force-uninstall','--verbose-logging')
    if (-not $binary.FullName.StartsWith($env:LOCALAPPDATA,[StringComparison]::OrdinalIgnoreCase)) {$argsList+='--system-level'}
    $p=Start-Process $uninstaller -ArgumentList $argsList -WindowStyle Hidden -PassThru
    if (-not $p.WaitForExit(120000)) {throw 'Runtime uninstaller timed out.'}
    "Runtime uninstall returned $($p.ExitCode)"
}
for ($i=0;$i -lt 15;$i++) {
    $state=RuntimeState
    if (!$state.Versions.Count -and !$state.Binaries.Count){break}
    Start-Sleep -Seconds 2
}
if ($state.Versions.Count -or $state.Binaries.Count -or (Get-Process msedgewebview2 -ErrorAction SilentlyContinue)) {throw 'WebView2 absent baseline could not be established.'}
'PASS Immediately before Wire setup: no WebView2 registration, runtime binaries or running processes.'
$install=Join-Path $env:RUNNER_TEMP 'wire-alpha-installed'
if (Test-Path $install){throw 'Install destination already exists.'}
$subscription=Register-CimIndicationEvent -Namespace root/cimv2 -Query "SELECT * FROM Win32_ProcessStartTrace WHERE ProcessName='MicrosoftEdgeWebview2Setup.exe' OR ProcessName='MicrosoftEdgeUpdate.exe'" -SourceIdentifier WireSetupTrace
try {
    $p=Start-Process $setup -ArgumentList "/S /D=$install" -WindowStyle Hidden -PassThru
    if (!$p.WaitForExit(360000) -or $p.ExitCode -ne 0){throw "Wire setup failed (exit $($p.ExitCode))."}
    $events=@(Get-Event -SourceIdentifier WireSetupTrace -ErrorAction SilentlyContinue)
    $names=@($events | ForEach-Object {$_.SourceEventArgs.NewEvent.ProcessName})
    "Processes observed during Wire setup: $($names -join ', ')"
} finally {Unregister-Event -SourceIdentifier WireSetupTrace}
$state=RuntimeState
if (!$state.Versions.Count -or !$state.Binaries.Count){throw 'Setup did not provision WebView2.'}
$sig=Get-AuthenticodeSignature -LiteralPath $state.Binaries[0].FullName
if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch 'Microsoft Corporation') {throw 'Installed WebView2 signature failed verification.'}
"PASS After Wire setup: Microsoft-signed WebView2 $($state.Versions -join ', '); $($state.Binaries.Count) runtime binaries."
$exe=Join-Path $install 'smartai-wire.exe'
if (!(Test-Path $exe)){throw 'Installed executable missing.'}
"WIRE_EXE=$exe" >> $env:GITHUB_ENV
