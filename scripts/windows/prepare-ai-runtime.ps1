$ErrorActionPreference = 'Stop'
Set-Location (Resolve-Path "$PSScriptRoot/../..")
$root = (New-Item -ItemType Directory -Force target/windows-ai).FullName
$packages = @(
    @('microsoft.ml.onnxruntime.directml', '1.24.4', '57e9f11b73437bef7a309496135d4c1f96b1a8e9ddba60013fa27bfc1d788681', 'ort'),
    @('microsoft.ai.directml', '1.15.4', '4e7cb7ddce8cf837a7a75dc029209b520ca0101470fcdf275c1f49736a3615b9', 'dml')
)
foreach ($package in $packages) {
    $name, $version, $sha, $folder = $package
    $zip = Join-Path $root "$name.$version.zip"
    if (!(Test-Path -LiteralPath $zip)) {
        $url = "https://api.nuget.org/v3-flatcontainer/$name/$version/$name.$version.nupkg"
        Invoke-WebRequest $url -OutFile "$zip.partial"
        Move-Item -LiteralPath "$zip.partial" -Destination $zip -Force
    }
    if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $sha) {
        throw "Runtime package checksum mismatch: $name"
    }
    Expand-Archive -LiteralPath $zip -DestinationPath "$root/$folder" -Force
}
