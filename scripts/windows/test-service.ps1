#Requires -RunAsAdministrator
$ErrorActionPreference = 'Stop'
Set-Location (Resolve-Path "$PSScriptRoot/../..")
$register = './target/x86_64-pc-windows-msvc/release/register.ps1'
$key = 'HKLM:\SOFTWARE\Classes\CLSID\{27591ACA-8FF0-45F5-9633-26E9910BAF83}'
if (Test-Path $key) { throw 'Run on a clean test machine without EasySmartInput installed.' }
& $register
try {
    $test = Start-Process './target/windows/Release/ServiceSmoke.exe' -ArgumentList '--headless' -PassThru -NoNewWindow
    if (!$test.WaitForExit(30000)) {
        $test.Kill()
        throw 'TSF smoke test timed out'
    }
    if ($test.ExitCode) { throw "TSF smoke test failed ($($test.ExitCode))" }
    $settings = Start-Process './target/x86_64-pc-windows-msvc/release/EasySmartInputSettings.exe' `
        -ArgumentList '--check-controls' -PassThru
    if (!$settings.WaitForExit(30000)) {
        $settings.Kill()
        throw 'Settings window check timed out'
    }
    if ($settings.ExitCode) { throw "Settings window check failed ($($settings.ExitCode))" }
    Write-Host 'Settings created with all 21 domain packs'
} finally {
    Get-Process EasySmartInputHost -ErrorAction SilentlyContinue | Stop-Process -Force
    & $register -Remove
    if (Test-Path $key) { throw 'COM class is still registered' }
}
