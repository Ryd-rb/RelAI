[CmdletBinding()]
param(
    [string]$Data = (Join-Path $env:LOCALAPPDATA 'RelAI'),
    [ValidateRange(0,65535)]
    [int]$Port = 0,
    [ValidateSet('relay','activity','graph','tools','models','dictionary','open')]
    [string]$View,
    [switch]$Headless,
    [switch]$ExternalProvider,
    [switch]$CheckProvider
)
$ErrorActionPreference = 'Stop'
if ($CheckProvider -and ($Headless -or $PSBoundParameters.ContainsKey('Port'))) {
    throw '-CheckProvider cannot be combined with -Headless or an explicit -Port.'
}
if ($View -and ($Headless -or $CheckProvider -or $PSBoundParameters.ContainsKey('Port'))) {
    throw '-View selects a native window. Use it with the desktop launcher.'
}
$root = $PSScriptRoot
$exe = & (Join-Path $root 'Get-FluxR.ps1')
$bundle = Join-Path $root 'app'
$hostArgs = @()
if (!$ExternalProvider) { $hostArgs += '--with-service' }
if ($CheckProvider) {
    $hostArgs += @('test', $bundle, (Join-Path $root 'tests/live'), '--live')
} else {
    $hostArgs += @($bundle, $Data)
    if ($Headless -or $PSBoundParameters.ContainsKey('Port')) { $hostArgs += @('--headless', "$Port") }
    elseif ($View) { $hostArgs += @('--view', $View.ToLowerInvariant()) }
}
& $exe @hostArgs
if ($LASTEXITCODE -ne 0) { throw "RelAI exited with status $LASTEXITCODE." }
