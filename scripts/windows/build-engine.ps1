$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location (Resolve-Path "$PSScriptRoot/../..")
$target = 'x86_64-pc-windows-msvc'
$out = "target/$target/release"
$resources = "$out/resources"
New-Item -ItemType Directory -Force "$resources/dictionaries" | Out-Null
rustc -Vv
Write-Host "Windows SDK $env:WindowsSDKVersion"
cargo test --locked --workspace
$messages = cargo build --locked --release --target $target -p easysmartinput-ffi -p easysmartinput-win-host --message-format=json-render-diagnostics
$build = @($messages | ConvertFrom-Json | Where-Object {
    $_.reason -eq 'build-script-executed' -and $_.package_id -match 'easysmartinput-core'
})
if ($build.Count -ne 1) { throw 'Expected one generated domain index' }
Copy-Item "$($build[0].out_dir)/domains.bin" "$resources/dictionaries"
Copy-Item resources/english-terms.txt,THIRD_PARTY_NOTICES.md,LICENSE $resources
Copy-Item resources/dictionaries/domains.json,resources/dictionaries/developer.csv "$resources/dictionaries"
Copy-Item -Recurse -Force resources/dictionaries/generated "$resources/dictionaries"
