param([Parameter(Mandatory)][int]$Lap)
$ErrorActionPreference='Stop'
if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted') {throw 'Disposable runner required'}
$root=$env:RUNNER_TEMP
$launcher=Join-Path $root "wire-session-$Lap.ps1"
$pidFile=Join-Path $root "wire-pid-$Lap.txt"
$exe=$env:WIRE_EXE
@"
`$ErrorActionPreference='Stop'
try {
  `$env:WEBVIEW2_USER_DATA_FOLDER='$root/webview-$Lap'
  `$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-address=127.0.0.1 --remote-debugging-port=$(19200+$Lap)'
  `$p=Start-Process -FilePath '$exe' -ArgumentList '--library-dir', '"$root/wire-clean-profile"' -PassThru
  [IO.File]::WriteAllText('$pidFile',[string]`$p.Id)
} catch { [IO.File]::WriteAllText('$pidFile.err',[string]`$_);exit 1 }
"@ | Set-Content -LiteralPath $launcher
$user=[Security.Principal.WindowsIdentity]::GetCurrent().Name
$task="Wire-alpha-UI-$Lap"
$action=New-ScheduledTaskAction -Execute powershell.exe -Argument "-NoProfile -NonInteractive -ExecutionPolicy Bypass -File `"$launcher`""
$principal=New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Limited
Register-ScheduledTask -TaskName $task -Principal $principal -Action $action -Force | Out-Null
Start-ScheduledTask -TaskName $task
try {
 for ($n=0;$n -lt 60;$n++){if(Test-Path $pidFile){Get-Content $pidFile;return};if(Test-Path "$pidFile.err"){throw (Get-Content "$pidFile.err")};Start-Sleep -Milliseconds 500}
 throw "Limited launch failed: $((Get-ScheduledTaskInfo -TaskName $task).LastTaskResult)"
} finally {Unregister-ScheduledTask -TaskName $task -Confirm:$false}
