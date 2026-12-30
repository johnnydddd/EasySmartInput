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

$payload = (Resolve-Path target/x86_64-pc-windows-msvc/release).Path
$profile = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'EasySmartInput'
$installedModel = Join-Path $profile 'Models/ckip-onnx-v1'
$preferences = Join-Path $model 'previous-preferences.json'
$tip = 'HKLM:\SOFTWARE\Classes\CLSID\{27591ACA-8FF0-45F5-9633-26E9910BAF83}'
if ((Test-Path $tip) -or (Test-Path -LiteralPath $installedModel)) {
    throw 'Run AI integration on a clean test machine.'
}
& "$payload/register.ps1"
try {
    & ./scripts/windows/install-ai-model.ps1 $archive $sha
    python windows/tests/ai_profile.py "$payload/EngineSmoke.exe" "$payload/resources" $profile $preferences enable
    $smoke = Start-Process './target/windows/Release/ServiceSmoke.exe' -ArgumentList '--ai-headless' -PassThru -NoNewWindow
    if (!$smoke.WaitForExit(30000)) {
        $smoke.Kill()
        throw 'TSF AI test timed out'
    }
    if ($smoke.ExitCode) { throw "TSF AI test failed ($($smoke.ExitCode))" }
} finally {
    try {
        if (Test-Path -LiteralPath $preferences) {
            python windows/tests/ai_profile.py "$payload/EngineSmoke.exe" "$payload/resources" $profile $preferences restore
        }
    } finally {
        Get-Process EasySmartInputHost -ErrorAction SilentlyContinue | Stop-Process -Force
        & "$payload/register.ps1" -Remove
        if (Test-Path -LiteralPath $installedModel) { Remove-Item -LiteralPath $installedModel -Recurse -Force }
    }
}
