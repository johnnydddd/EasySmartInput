$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location (Resolve-Path "$PSScriptRoot/../..")
$archive = (Resolve-Path target/ai-model/EasySmartInput-CKIP-ONNX-INT8.zip).Path
$sha = ((Get-Content "$archive.sha256" -Raw) -split '\s+')[0]
if ((Get-FileHash $archive -Algorithm SHA256).Hash -ne $sha) { throw 'AI archive checksum mismatch' }
$model = (New-Item -ItemType Directory -Force target/model-smoke).FullName
Expand-Archive -LiteralPath $archive -DestinationPath $model -Force
$worker = (Resolve-Path target/x86_64-pc-windows-msvc/release/resources/ai/EasySmartInputAI.exe).Path
python windows/tests/ai_worker.py $worker $model
python windows/tests/ai_worker.py $worker $model --directml
