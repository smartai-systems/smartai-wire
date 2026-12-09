$ErrorActionPreference='Stop'
if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:GITHUB_ACTIONS -ne 'true') {throw 'Disposable Windows runner required'}
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes,System.Windows.Forms
$library=Join-Path $env:RUNNER_TEMP 'wire-desktop-test'
if(Test-Path $library){throw 'A fresh profile is required'}
$exe=$env:WIRE_EXE
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--force-renderer-accessibility'
$tree=[System.Windows.Automation.TreeScope]::Descendants
function Open-Wire {
  $script:reader=Start-Process -FilePath $exe -ArgumentList '--library-dir', ('"'+$library+'"') -PassThru
  for($i=0;$i -lt 100;$i++){$reader.Refresh();if($reader.MainWindowHandle -ne 0){break};if($reader.HasExited){throw "Wire exited: $($reader.ExitCode)"};Start-Sleep -Milliseconds 200}
  $script:window=[System.Windows.Automation.AutomationElement]::FromHandle($reader.MainWindowHandle)
  "Wire process $($reader.Id), desktop session $($reader.SessionId), window '$($reader.MainWindowTitle)'"
}
function Close-Wire {if($reader -and !$reader.HasExited){if(!$reader.CloseMainWindow() -or !$reader.WaitForExit(12000)){throw 'Wire did not close gracefully'}}}
function Element([string]$name,[string]$kind='',[switch]$Contains,[int]$Tries=55,[string]$Alternative=''){
  $condition=if(!$kind){[System.Windows.Automation.Condition]::TrueCondition}else{[System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ControlTypeProperty,[System.Windows.Automation.ControlType]::$kind)}
  if (!$Contains){
    $prop=[System.Windows.Automation.AutomationElement]::NameProperty
    $byName=[System.Windows.Automation.PropertyCondition]::new($prop,$name)
    if($Alternative){$byName=[System.Windows.Automation.OrCondition]::new($byName,[System.Windows.Automation.PropertyCondition]::new($prop,$Alternative))}
    $condition=[System.Windows.Automation.AndCondition]::new($condition,$byName)
  }
  for($n=0;$n -lt $Tries;$n++){
    if($Contains){$found=$window.FindAll($tree,$condition) | Where-Object {$_.Current.Name -and $_.Current.Name.Contains($name)} | Select-Object -First 1}
    else{$found=$window.FindFirst($tree,$condition)}
    if($found -and $found.Current.IsEnabled){return $found}
    Start-Sleep -Milliseconds 400
  }
  $labels=($window.FindAll($tree,[System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object {$_.Current.Name} | Where-Object {$_} | Select-Object -First 75) -join ' | '
  throw "Missing '$name' ($kind). Visible controls: $labels"
}
function Press($element){
  Write-Host "Activate: $($element.Current.Name)"
  try{$element.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()}
  catch{
    try{$element.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()}
    catch{$element.SetFocus();[System.Windows.Forms.SendKeys]::SendWait(' ')}
  }
}
function Enter-Text($element,[string]$value){
  $element.SetFocus()
  $element.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue($value)
}
function Navigate([string]$name,[string]$expected,[string]$kind){
  # Accessibility nodes may appear before a newly launched WebView has focus.
  # Repeat navigation only after observing that its destination hasn't opened.
  for($attempt=0;$attempt -lt 4;$attempt++){
    $button=Element $name 'Button'
    if($attempt -eq 0){Press $button}else{$button.SetFocus();[System.Windows.Forms.SendKeys]::SendWait('{ENTER}')}
    try{$null=Element $expected $kind -Tries 8;return}catch{if($attempt -eq 3){throw}}
  }
}
function Stories {
  $script=@'
import json,sqlite3,sys,pathlib
p=pathlib.Path(sys.argv[1]).as_uri()+"?mode=ro"
c=sqlite3.connect(p,uri=True)
print(json.dumps([dict(title=r[0],saved=bool(r[1]),body=r[2][:70]) for r in c.execute("select s.title,s.saved,s.body from story s join feed f on f.id=s.feed where f.url='https://go.dev/blog/feed.atom' order by s.id")]))
'@
  $raw=$script | python - (Join-Path $library 'wire.sqlite3')
  if($LASTEXITCODE){throw 'Library inspection failed'}
  return ($raw|ConvertFrom-Json)
}
$nics=@()
try{
  Open-Wire
  Press (Element 'Feed library' 'Button')
  Enter-Text (Element 'Search packs or channels' 'Edit') 'Go Blog'
  Press (Element 'Subscribe to Go Blog' 'Button')
  Press (Element 'Read stories from Go Blog' 'Button')
  # Newer readers open the first article automatically when selecting a feed.
  $first=Element 'Save story' 'Button' -Alternative 'Read first story'
  if($first.Current.Name -eq 'Read first story'){Press $first}
  Press (Element 'Save story' 'Button')
  for($i=0;$i -lt 30;$i++){$rows=@(Stories);$saved=$rows|Where-Object saved|Select-Object -First 1;if($saved){break};Start-Sleep -Milliseconds 300}
  if(!$saved -or !$saved.body){throw 'The saved public feed item or its text was missing'}
  "PASS Catalog subscription downloaded $($rows.Count) public Go Blog stories; saved '$($saved.title)' with cached text."
  Close-Wire
  $nics=@(Get-NetAdapter | Where-Object Status -eq Up)
  if(!$nics.Count){throw 'No online network adapter to disconnect'}
  foreach($nic in $nics){Disable-NetAdapter -Name $nic.Name -Confirm:$false}
  if(@(Get-NetAdapter|Where-Object Status -eq Up).Count){throw 'VM still has an active network adapter'}
  'PASS All guest network adapters are down. Restarting the installed app offline.'
  Open-Wire
  $null=Element 'Saved 1' 'Button'
  Navigate 'Saved 1' 'Read first story' 'Button'
  Press (Element 'Read first story' 'Button')
  $null=Element $saved.title 'Text' -Contains
  $null=Element 'Saved' 'Button'
  Write-Host "PASS Found and reopened '$($saved.title)' in Saved after the offline restart."
  Navigate 'Semantic search' 'Search by meaning' 'Edit'
  Press (Element 'Downloaded stories' 'Button')
  $query='Articles about '+$saved.title
  Enter-Text (Element 'Search by meaning' 'Edit') $query
  Press (Element 'Search' 'Button')
  $hit=Element $saved.title 'Button' -Contains
  if($hit.Current.Name -notmatch '^Downloaded story\s'){throw "Unexpected search hit type: $($hit.Current.Name)"}
  Press $hit
  $null=Element 'Saved' 'Button'
  $fragment=(($saved.body -split '\r?\n')[0]).Trim()
  if($fragment.Length -gt 36){$fragment=$fragment.Substring(0,36)}
  if(!$fragment){throw 'Missing excerpt'}
  $null=Element $fragment 'Text' -Contains
  if(@(Get-NetAdapter|Where-Object Status -eq Up).Count){throw 'Unexpected network reconnection'}
  "PASS Offline semantic search '$query' found '$($saved.title)'; opened the article and verified its saved control and downloaded text."
} finally {
  foreach($nic in $nics){Enable-NetAdapter -Name $nic.Name -Confirm:$false}
  Close-Wire
}
