[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$exe = & (Join-Path $PSScriptRoot 'Get-FluxR.ps1')
$failedSuites = @()
foreach ($suite in 'offline','transport') {
    & $exe test (Join-Path $PSScriptRoot 'app') (Join-Path $PSScriptRoot "tests/$suite")
    if ($LASTEXITCODE -ne 0) { $failedSuites += $suite }
}
if ($failedSuites.Count) { throw "FluxR tests failed in $($failedSuites -join ', ')." }
