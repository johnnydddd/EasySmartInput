$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location (Resolve-Path "$PSScriptRoot/../..")
$target = 'x86_64-pc-windows-msvc'
$out = "target/$target/release"
$resources = "$out/resources"
New-Item -ItemType Directory -Force "$resources/dictionaries" | Out-Null
New-Item -ItemType Directory -Force "$out/x86" | Out-Null
rustc -Vv
Write-Host "Windows SDK $env:WindowsSDKVersion"
foreach ($test in 'InputGateTests', 'EditSessionTests') {
    cl.exe /nologo /std:c++17 /EHsc /W4 /WX /utf-8 "windows/tests/$test.cpp" "/Fe:$out/$test.exe" "/Fo:$out/$test.obj" ole32.lib uuid.lib user32.lib
    & "$out/$test.exe"
}
if ($env:ESI_ENGINE_CACHE_HIT -ne 'true') {
    & "$PSScriptRoot/build-engine.ps1"
}
cl.exe /nologo /std:c++17 /EHsc /W4 /WX /utf-8 /MD windows/tests/EngineSmoke.cpp "/Fe:$out/EngineSmoke.exe" "/Fo:$out/EngineSmoke.obj" "$out/easysmartinput_ffi.lib" ws2_32.lib userenv.lib bcrypt.lib ntdll.lib advapi32.lib kernel32.lib ole32.lib shell32.lib synchronization.lib
python windows/tests/engine_smoke.py "$out/EngineSmoke.exe" $resources

# 若前端單檔不存在且環境提供 yarn，則自動建置 Windows 11 設定介面單檔
if (!(Test-Path -LiteralPath 'windows/settings-ui/dist/index.html') -and (Get-Command yarn -ErrorAction SilentlyContinue)) {
    Push-Location windows/settings-ui
    try {
        yarn install --frozen-lockfile
        yarn typecheck
        yarn build
    } finally {
        Pop-Location
    }
}

& "$PSScriptRoot/prepare-ai-runtime.ps1"
& "$PSScriptRoot/prepare-webview2.ps1"

# 1. 建置 64 位元完整元件（Thin TSF x64、WebView2 設定程式、AI Worker、安裝器 CustomAction）
cmake -S windows -B target/windows -A x64
cmake --build target/windows --config Release
Copy-Item target/windows/Release/EasySmartInput.dll $out
Copy-Item scripts/windows/register.ps1 $out
Copy-Item target/windows/Release/EasySmartInputSettings.exe $out
Copy-Item target/windows-webview2/sdk/build/native/x64/WebView2Loader.dll $out

# 2. 建置 32 位元 Thin TSF DLL（供 32 位元桌面應用程式連線同一 Per-User Host）
cmake -S windows -B target/windows-x86 -A Win32 -DESI_TSF_ONLY=ON
cmake --build target/windows-x86 --config Release
Copy-Item target/windows-x86/Release/EasySmartInput.dll "$out/x86/EasySmartInput.dll"

$ai = (New-Item -ItemType Directory -Force "$resources/ai").FullName
Copy-Item target/windows/Release/EasySmartInputAI.exe $ai
Copy-Item target/windows-ai/ort/runtimes/win-x64/native/*.dll $ai
Copy-Item target/windows-ai/dml/bin/x64-win/DirectML.dll $ai
Copy-Item target/windows-ai/ort/LICENSE "$ai/ONNXRuntime-LICENSE.txt"
Copy-Item target/windows-ai/ort/ThirdPartyNotices.txt "$ai/ONNXRuntime-ThirdPartyNotices.txt"
Copy-Item target/windows-ai/dml/LICENSE.txt "$ai/DirectML-LICENSE.txt"
Copy-Item target/windows-ai/dml/LICENSE-CODE.txt "$ai/DirectML-LICENSE-CODE.txt"
Copy-Item scripts/windows/install-ai-model.ps1 $ai
