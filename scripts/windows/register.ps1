#Requires -RunAsAdministrator
[CmdletBinding()]
param([switch]$Remove)
$ErrorActionPreference = 'Stop'
if (![Environment]::Is64BitProcess) { throw 'Use 64-bit PowerShell.' }
$dll = Join-Path $PSScriptRoot 'EasySmartInput.dll'
if (!(Test-Path -LiteralPath $dll -PathType Leaf)) { throw "Missing $dll" }
$argsList = @('/s')
if ($Remove) { $argsList += '/u' }
$argsList += ('"' + $dll + '"')
$process = Start-Process "$env:WINDIR/System32/regsvr32.exe" -ArgumentList $argsList -Wait -PassThru
if ($process.ExitCode -ne 0) { throw "Registration tool exited with $($process.ExitCode)" }
