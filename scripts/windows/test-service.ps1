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
} finally {
    & $register -Remove
    if (Test-Path $key) { throw 'COM class is still registered' }
}
