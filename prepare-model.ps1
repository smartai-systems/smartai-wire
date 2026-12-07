param([string]$SourceDirectory)
$ErrorActionPreference = 'Stop'
$revision = 'bf8b056651a2c21b8d2565580b8569da283cab23'
$manifest = @'
F65D0F325FAADC1E121C319E2FAA41170D3FA07D8C89ABD48CA5358D9A223DE2  model.safetensors
E67E803F624FB4D67DEA1C730D06E1067E1B14D830E2C2202569E3EF0F70BB50  tokenizer.json
'@
$modelDir = Join-Path $PSScriptRoot 'src-tauri/model'
New-Item -ItemType Directory -Path $modelDir -Force | Out-Null
foreach ($line in $manifest.Split([char]10)) {
    $expectedHash, $name = $line.Trim() -split '\s+', 2
    $target = Join-Path $modelDir $name
    if ((Test-Path -LiteralPath $target) -and (Get-FileHash -LiteralPath $target).Hash -eq $expectedHash) { continue }
    $pending = Join-Path $modelDir ([guid]::NewGuid().ToString() + '.partial')
    try {
        if ($SourceDirectory) {
            Copy-Item -LiteralPath (Join-Path $SourceDirectory $name) -Destination $pending
        } else {
            Invoke-WebRequest -UseBasicParsing -Uri "https://huggingface.co/minishlab/potion-base-8M/resolve/$revision/$name" -OutFile $pending
        }
        if ((Get-FileHash -LiteralPath $pending).Hash -ne $expectedHash) { throw "Unexpected SHA-256 for $name." }
        Move-Item -LiteralPath $pending -Destination $target -Force
    } finally {
        if (Test-Path -LiteralPath $pending) { Remove-Item -LiteralPath $pending }
    }
}
