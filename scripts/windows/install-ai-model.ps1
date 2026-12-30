[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Archive,
    [Parameter(Mandatory)][ValidatePattern('^[A-Fa-f0-9]{64}$')][string]$Sha256,
    [switch]$DirectML
)
$ErrorActionPreference = 'Stop'
$Archive = (Resolve-Path -LiteralPath $Archive).Path
if ((Get-FileHash -LiteralPath $Archive -Algorithm SHA256).Hash -ne $Sha256) {
    throw 'Model checksum mismatch.'
}
$models = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'EasySmartInput/Models'
$destination = Join-Path $models 'ckip-onnx-v1'
if (Test-Path -LiteralPath $destination) {
    throw "Model already exists at $destination. Close the applications using it and move the old model folder before replacing it."
}
$staging = Join-Path $models ([guid]::NewGuid().ToString())
New-Item -ItemType Directory -Force -Path $staging | Out-Null
$expected = @{'model.onnx'=734003200; 'vocab.txt'=1048576; 'COPYING.GPL-3.0'=131072; 'MODEL-SOURCE.txt'=131072}
try {
    $zip = [IO.Compression.ZipFile]::OpenRead($Archive)
    try {
        $seen = @{}
        foreach ($item in $zip.Entries) {
            $name = $item.FullName
            if (!$expected.ContainsKey($name) -or $seen.ContainsKey($name) -or
                $item.Length -lt 1 -or $item.Length -gt $expected[$name]) { throw 'Unexpected model archive entry.' }
            $seen[$name] = $true
            [IO.Compression.ZipFileExtensions]::ExtractToFile($item, (Join-Path $staging $name))
        }
        if ($seen.Count -ne $expected.Count) { throw 'Missing required model files.' }
    } finally { $zip.Dispose() }
    if ($DirectML) { New-Item -ItemType File (Join-Path $staging 'use-directml') | Out-Null }
    [IO.Directory]::Move($staging, $destination)
    Write-Host "Installed the optional model at $destination"
} finally {
    if (Test-Path -LiteralPath $staging) { Remove-Item -LiteralPath $staging -Recurse -Force }
}
