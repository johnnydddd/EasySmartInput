#Requires -RunAsAdministrator
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location (Resolve-Path "$PSScriptRoot/../..")
$folder = (Resolve-Path target/windows-msi).Path
$version = (Get-Content version.json -Raw | ConvertFrom-Json).version
$release = Join-Path $folder "EasySmartInput-$version-windows-x64-preview.msi"
$baseline = Join-Path $folder 'baseline.msi'
$rollback = Join-Path $folder 'rollback-test.msi'
$tip = 'HKLM:\SOFTWARE\Classes\CLSID\{27591ACA-8FF0-45F5-9633-26E9910BAF83}\InprocServer32'
$profile = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'EasySmartInput'
$serviceTest = (Resolve-Path target/windows/Release/ServiceSmoke.exe).Path
if (Test-Path $tip) { throw 'Use a clean VM without an existing EasySmartInput registration.' }

function Invoke-Msi([string]$Action, [string]$Package, [string]$Test, [int[]]$Expected = @(0)) {
    $log = Join-Path $folder "$Test.log"
    $options = @($Action, ('"' + $Package + '"'), '/qn', '/norestart', 'REBOOT=ReallySuppress',
                 '/L*v', ('"' + $log + '"'))
    $process = Start-Process "$env:WINDIR/System32/msiexec.exe" -ArgumentList $options -Wait -PassThru
    if ($process.ExitCode -notin $Expected) {
        Select-String -Path $log -Pattern 'EasySmartInput:|Return value 3|Error [0-9]{4}' -Context 1,1 |
            Select-Object -Last 12 | Out-Host
        throw "$Test returned unexpected exit code $($process.ExitCode)"
    }
    Write-Host "$Test passed (exit $($process.ExitCode))"
}

function Test-Installed([string]$ExpectedPath) {
    $actual = (Get-Item $tip).GetValue('')
    if ($actual -ne $ExpectedPath -or !(Test-Path -LiteralPath $actual)) {
        throw "Expected registered DLL at $ExpectedPath, found $actual"
    }
    Get-Process EasySmartInputHost -ErrorAction SilentlyContinue | Stop-Process -Force
    $test = Start-Process $serviceTest -ArgumentList '--headless' -PassThru -NoNewWindow
    if (!$test.WaitForExit(30000)) {
        $test.Kill()
        throw 'Installed TSF smoke test timed out'
    }
    if ($test.ExitCode) { throw "Installed TSF test failed ($($test.ExitCode))" }
    Get-Process EasySmartInputHost -ErrorAction SilentlyContinue | Stop-Process -Force
}

function Test-Profile([string]$Mode) {
    $driver = Resolve-Path target/x86_64-pc-windows-msvc/release/EngineSmoke.exe
    $resources = Resolve-Path target/x86_64-pc-windows-msvc/release/resources
    python windows/tests/msi-profile.py $driver.Path $resources.Path $profile $Mode
    if ($LASTEXITCODE) { throw "Personal SQLite profile $Mode failed" }
}

$hold = $null
$signal = Join-Path $folder 'release-dll'
$ready = Join-Path $folder 'dll-loaded'
try {
    Invoke-Msi /i $baseline 'first-install'
    $old = (Get-Item $tip).GetValue('')
    Test-Installed $old
    $oldVersion = Split-Path (Split-Path $old) -Leaf
    if ([version]$oldVersion -ge [version]$version) { throw 'Baseline must live in its own older version directory' }
    if (!(Test-Path -LiteralPath "$profile/user.sqlite3")) { throw 'Missing profile from first input' }
    $marker = Join-Path $profile ("msi-test-" + [guid]::NewGuid() + ".txt")
    'Keep this profile' | Set-Content -LiteralPath $marker -Encoding ascii
    Test-Profile 'seed'

    Invoke-Msi /i $rollback 'rollback-upgrade' @(1603)
    $failure = Get-Content "$folder/rollback-upgrade.log" -Raw
    if ($failure -notmatch 'Intentional installer rollback test' -or
        $failure -notmatch 'EasySmartInput: Register TSF profile \(HRESULT 0x00000000\)') {
        throw 'Upgrade did not reach the intended rollback point'
    }
    Test-Installed $old
    Test-Profile 'after rollback'
    if (Test-Path (Join-Path (Split-Path (Split-Path $old)) "$version/EasySmartInput.dll")) {
        throw 'Rollback left the failed version on disk'
    }

    $hold = Start-Process $serviceTest -ArgumentList @('--hold-dll', ('"' + $old + '"'),
        ('"' + $ready + '"'), ('"' + $signal + '"')) -PassThru -NoNewWindow
    for ($attempt = 0; $attempt -lt 100 -and !(Test-Path $ready); $attempt++) {
        if ($hold.HasExited) { throw "DLL holder exited early ($($hold.ExitCode))" }
        Start-Sleep -Milliseconds 100
    }
    if (!(Test-Path $ready)) { throw 'Old DLL is not loaded' }
    Invoke-Msi /i $release 'upgrade-with-dll-loaded' @(0, 3010)
    if ($hold.HasExited) { throw 'Upgrade closed the application that held the old DLL' }
    $new = Join-Path (Split-Path (Split-Path $old)) "$version/EasySmartInput.dll"
    Test-Installed $new
    Test-Profile 'after upgrade'
    New-Item -ItemType File $signal | Out-Null
    if (!$hold.WaitForExit(15000) -or $hold.ExitCode) { throw 'Could not release the old DLL' }

    Invoke-Msi /i $baseline 'reject-downgrade' @(1603)
    Test-Installed $new
    Invoke-Msi /x $release 'uninstall' @(0, 3010)
    if ((Test-Path $tip) -or (Test-Path -LiteralPath $new)) { throw 'Uninstall left the new service registered or on disk' }
    if (!(Test-Path -LiteralPath "$profile/user.sqlite3") -or
        (Get-Content -LiteralPath $marker -Raw).Trim() -ne 'Keep this profile') {
        throw 'Upgrade or uninstall removed personal data'
    }
    $profileCheck = Start-Process $serviceTest -ArgumentList '--check-unregistered' -PassThru -NoNewWindow
    if (!$profileCheck.WaitForExit(15000)) {
        $profileCheck.Kill()
        throw 'TSF profile removal check timed out'
    }
    if ($profileCheck.ExitCode) { throw 'TSF language profile remains registered' }
    Test-Profile 'after uninstall'
    Write-Host 'Installer lifecycle and profile preservation passed'
} finally {
    if ($hold -and !$hold.HasExited) {
        New-Item -ItemType File -Force $signal | Out-Null
        if (!$hold.WaitForExit(5000)) { $hold.Kill() }
    }
    if ($marker -and (Test-Path -LiteralPath $marker)) { Remove-Item -LiteralPath $marker }
    if (Test-Path $tip) {
        foreach ($package in @($release, $baseline)) {
            Invoke-Msi /x $package ('cleanup-' + [IO.Path]::GetFileNameWithoutExtension($package)) @(0, 1605, 3010)
        }
    }
}
