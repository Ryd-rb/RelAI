[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
if ($env:FLUXR_APP_HOST) {
    return (Get-Command -Name $env:FLUXR_APP_HOST -CommandType Application -ErrorAction Stop).Source
}
$pin = Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot 'fluxr-runtime.json') | ConvertFrom-Json
$cache = Join-Path $env:LOCALAPPDATA "FluxR/releases/$($pin.sha256)"
$exe = Join-Path $cache 'fluxr-app-host.exe'
if ([IO.File]::Exists($exe) -and (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash -eq $pin.sha256) { return $exe }
[IO.Directory]::CreateDirectory($cache) | Out-Null
$download = Join-Path $cache ([Guid]::NewGuid().ToString('N') + '.download')
try {
    Invoke-WebRequest -Uri $pin.url -OutFile $download -TimeoutSec 120 -MaximumRetryCount 2
    if ((Get-FileHash -LiteralPath $download -Algorithm SHA256).Hash -ne $pin.sha256) { throw 'FluxR runtime digest mismatch.' }
    try { [IO.File]::Move($download, $exe, $true) }
    catch {
        if (![IO.File]::Exists($exe) -or (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash -ne $pin.sha256) { throw }
    }
    return $exe
} finally {
    if ([IO.File]::Exists($download)) { [IO.File]::Delete($download) }
}
