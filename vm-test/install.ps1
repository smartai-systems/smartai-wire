$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_OS -ne 'Windows' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'This setup test requires a disposable GitHub-hosted Windows VM.'
}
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
$release='https://github.com/smartai-systems/smartai-wire/releases/download/v0.1.0-alpha.1'
$setup=Join-Path $env:RUNNER_TEMP 'wire-alpha-setup.exe'
Invoke-WebRequest "$release/SmartAI-Wire-0.1.0-alpha.1-windows-x64-setup.exe" -OutFile $setup
$hash=(Get-FileHash -LiteralPath $setup).Hash.ToLowerInvariant()
if ($hash -ne 'e00186358c84fc76e6d2d983433e626017ebc650542895582a57640b6c77e704'){throw 'Published installer checksum mismatch.'}
"Published installer SHA-256 $hash"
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
