$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location (Resolve-Path "$PSScriptRoot/../..")
$target = 'x86_64-pc-windows-msvc'
$out = "target/$target/release"
$resources = "$out/resources"
New-Item -ItemType Directory -Force "$resources/dictionaries" | Out-Null
rustc -Vv
Write-Host "Windows SDK $env:WindowsSDKVersion"
foreach ($test in 'InputGateTests', 'EditSessionTests') {
    cl.exe /nologo /std:c++17 /EHsc /W4 /WX /utf-8 "windows/tests/$test.cpp" "/Fe:$out/$test.exe" "/Fo:$out/$test.obj" ole32.lib uuid.lib
    & "$out/$test.exe"
}
if ($env:ESI_ENGINE_CACHE_HIT -ne 'true') {
    cargo test --locked --workspace
    $messages = cargo build --locked --release --target $target -p easysmartinput-ffi --message-format=json-render-diagnostics
    $build = @($messages | ConvertFrom-Json | Where-Object {
        $_.reason -eq 'build-script-executed' -and $_.package_id -match 'easysmartinput-core'
    })
    if ($build.Count -ne 1) { throw 'Expected one generated domain index' }
    Copy-Item "$($build[0].out_dir)/domains.bin" "$resources/dictionaries"
    Copy-Item resources/english-terms.txt,THIRD_PARTY_NOTICES.md,LICENSE $resources
    Copy-Item resources/dictionaries/domains.json,resources/dictionaries/developer.csv "$resources/dictionaries"
    Copy-Item -Recurse -Force resources/dictionaries/generated "$resources/dictionaries"
}
cl.exe /nologo /std:c++17 /EHsc /W4 /WX /utf-8 /MD windows/tests/EngineSmoke.cpp "/Fe:$out/EngineSmoke.exe" "/Fo:$out/EngineSmoke.obj" "$out/easysmartinput_ffi.lib" ws2_32.lib userenv.lib bcrypt.lib ntdll.lib advapi32.lib kernel32.lib ole32.lib shell32.lib synchronization.lib
python windows/tests/engine_smoke.py "$out/EngineSmoke.exe" $resources
cmake -S windows -B target/windows -A x64
cmake --build target/windows --config Release
Copy-Item target/windows/Release/EasySmartInput.dll $out
Copy-Item scripts/windows/register.ps1 $out
Copy-Item target/windows/Release/EasySmartInputSettings.exe $out
