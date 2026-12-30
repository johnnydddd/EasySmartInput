[CmdletBinding()]
param([switch]$BuildTestPackages, [string]$SigningThumbprint)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location (Resolve-Path "$PSScriptRoot/../..")
$version = (Get-Content version.json -Raw | ConvertFrom-Json).version
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'MSI requires a three-part version.' }
$payload = (Resolve-Path target/x86_64-pc-windows-msvc/release).Path
$actions = (Resolve-Path target/windows/Release/InstallerActions.dll).Path
$output = (New-Item -ItemType Directory -Force target/windows-msi).FullName
$wix = Join-Path $output 'tool/wix.exe'
if (!(Test-Path -LiteralPath $wix)) {
    dotnet tool install wix --version 6.0.2 --tool-path "$output/tool"
}
function Sign-PackageFile([string]$Path) {
    if (!$SigningThumbprint) { return }
    signtool.exe sign /sha1 $SigningThumbprint /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 $Path
    signtool.exe verify /pa $Path
}
Sign-PackageFile "$payload/EasySmartInput.dll"
Sign-PackageFile "$payload/x86/EasySmartInput.dll"
Sign-PackageFile "$payload/EasySmartInputHost.exe"
Sign-PackageFile "$payload/EasySmartInputSettings.exe"
Sign-PackageFile $actions
Sign-PackageFile "$payload/resources/ai/EasySmartInputAI.exe"
$generated = Join-Path $output 'Resources.wxs'
python scripts/windows/wix-resources.py "$payload/resources" $generated
function Build-Msi([string]$Version, [string]$Name, [int]$ForceRollback) {
    $code = python -c "import sys,uuid; print(uuid.uuid5(uuid.UUID('c5c41cc6-8ceb-4bfb-abbd-0cf2eba6b10c'), sys.argv[1]))" "$Version/$ForceRollback"
    $file = Join-Path $output $Name
    $definitions = @('-d', "Version=$Version", '-d', "Payload=$payload", '-d', "Actions=$actions",
        '-d', "ForceRollback=$ForceRollback", '-d', "ProductCode={$code}")
    $prevPref = $PSNativeCommandUseErrorActionPreference
    $PSNativeCommandUseErrorActionPreference = $false
    $wixOut = & $wix build -arch x64 -o $file @definitions windows/installer/Package.wxs $generated 2>&1
    $wixCode = $LASTEXITCODE
    $PSNativeCommandUseErrorActionPreference = $prevPref
    $wixOut | ForEach-Object { Write-Host $_ }
    if ($wixCode -ne 0) {
        foreach ($line in ($wixOut | ForEach-Object { "$_" } | Select-Object -First 8)) {
            Write-Host "::error title=WiX build::$line"
        }
        throw "WiX build failed ($wixCode)"
    }
    Sign-PackageFile $file
    $digest = (Get-FileHash $file -Algorithm SHA256).Hash.ToLowerInvariant()
    "$digest  $Name" | Set-Content -Encoding ascii "$file.sha256"
}
Build-Msi $version "EasySmartInput-$version-windows-x64-preview.msi" 0
if ($BuildTestPackages) {
    $parts = $version.Split('.')
    if ([int]$parts[2] -lt 1) { throw 'Supply a previous MSI version for the upgrade test.' }
    $previous = "$($parts[0]).$($parts[1]).$([int]$parts[2] - 1)"
    Build-Msi $previous 'baseline.msi' 0
    Build-Msi $version 'rollback-test.msi' 1
}
