$ErrorActionPreference = 'Stop'
Set-Location (Resolve-Path "$PSScriptRoot/../..")
$root = (New-Item -ItemType Directory -Force target/windows-webview2).FullName
$name = 'microsoft.web.webview2'
$version = '1.0.3240.44'
$sha = '8a8841b6d78c40010d7340287fd55e1355c717568aca7abcc3a14a86280babf7'
$zip = Join-Path $root "$name.$version.zip"
if (!(Test-Path -LiteralPath $zip)) {
    $url = "https://api.nuget.org/v3-flatcontainer/$name/$version/$name.$version.nupkg"
    Invoke-WebRequest $url -OutFile "$zip.partial"
    Move-Item -LiteralPath "$zip.partial" -Destination $zip -Force
}
if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $sha) {
    throw "WebView2 NuGet package checksum mismatch"
}
Expand-Archive -LiteralPath $zip -DestinationPath "$root/sdk" -Force
