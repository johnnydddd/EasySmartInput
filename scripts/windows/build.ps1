$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
Set-Location (Resolve-Path "$PSScriptRoot/../..")
$target = 'x86_64-pc-windows-msvc'
$out = "target/$target/release"
$resources = "$out/resources"
New-Item -ItemType Directory -Force "$resources/dictionaries" | Out-Null
New-Item -ItemType Directory -Force "$out/x86" | Out-Null

function Invoke-Checked([string]$Label, [scriptblock]$Command) {
    $lines = & $Command 2>&1 | Tee-Object -Variable captured
    $lines | ForEach-Object { Write-Host $_ }
    if ($LASTEXITCODE -ne 0) {
        $errs = @($captured | ForEach-Object { "$_" } | Where-Object { $_ -match 'error |fatal error|LNK\d+|RC\d+|CMake Error' } | Select-Object -First 8)
        if ($errs.Count -eq 0) {
            $errs = @($captured | ForEach-Object { "$_" } | Select-Object -Last 6)
        }
        foreach ($e in $errs) {
            Write-Host "::error title=$Label::$e"
        }
        throw "$Label failed (exit $LASTEXITCODE)"
    }
}

rustc -Vv
Write-Host "Windows SDK $env:WindowsSDKVersion"
foreach ($test in 'InputGateTests', 'EditSessionTests') {
    Invoke-Checked "Compile $test" {
        cl.exe /nologo /std:c++17 /EHsc /W4 /WX /utf-8 "windows/tests/$test.cpp" "/Fe:$out/$test.exe" "/Fo:$out/$test.obj" ole32.lib uuid.lib user32.lib
    }
    Invoke-Checked "Run $test" { & "$out/$test.exe" }
}
if ($env:ESI_ENGINE_CACHE_HIT -ne 'true') {
    $PSNativeCommandUseErrorActionPreference = $true
    & "$PSScriptRoot/build-engine.ps1"
    $PSNativeCommandUseErrorActionPreference = $false
}
Invoke-Checked 'Compile EngineSmoke' {
    cl.exe /nologo /std:c++17 /EHsc /W4 /WX /utf-8 /MD windows/tests/EngineSmoke.cpp "/Fe:$out/EngineSmoke.exe" "/Fo:$out/EngineSmoke.obj" "$out/easysmartinput_ffi.lib" ws2_32.lib userenv.lib bcrypt.lib ntdll.lib advapi32.lib kernel32.lib ole32.lib shell32.lib synchronization.lib
}
Invoke-Checked 'Run engine_smoke.py' { python windows/tests/engine_smoke.py "$out/EngineSmoke.exe" $resources }

if (!(Test-Path -LiteralPath 'windows/settings-ui/dist/index.html') -and (Get-Command yarn -ErrorAction SilentlyContinue)) {
    Push-Location windows/settings-ui
    try {
        Invoke-Checked 'yarn install' { yarn install --frozen-lockfile }
        Invoke-Checked 'yarn typecheck' { yarn typecheck }
        Invoke-Checked 'yarn build' { yarn build }
    } finally {
        Pop-Location
    }
}

& "$PSScriptRoot/prepare-ai-runtime.ps1"
& "$PSScriptRoot/prepare-webview2.ps1"

# 1. 建置 64 位元完整元件（Thin TSF x64、WebView2 設定程式、AI Worker、安裝器 CustomAction）
Invoke-Checked 'CMake configure x64' { cmake -S windows -B target/windows -A x64 }
Invoke-Checked 'CMake build x64' { cmake --build target/windows --config Release }
Copy-Item target/windows/Release/EasySmartInput.dll $out
Copy-Item scripts/windows/register.ps1 $out
Copy-Item target/windows/Release/EasySmartInputSettings.exe $out
Copy-Item target/windows-webview2/sdk/build/native/x64/WebView2Loader.dll $out

# 2. 建置 32 位元 Thin TSF DLL（供 32 位元桌面應用程式連線同一 Per-User Host）
Invoke-Checked 'CMake configure x86' { cmake -S windows -B target/windows-x86 -A Win32 -DESI_TSF_ONLY=ON }
Invoke-Checked 'CMake build x86' { cmake --build target/windows-x86 --config Release }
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
