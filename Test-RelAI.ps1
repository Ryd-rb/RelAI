[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$exe = & (Join-Path $PSScriptRoot 'Get-FluxR.ps1')
foreach ($suite in 'offline','transport') {
    & $exe test (Join-Path $PSScriptRoot 'app') (Join-Path $PSScriptRoot "tests/$suite")
    if ($LASTEXITCODE -ne 0) { throw "The $suite FluxR suite failed." }
}
