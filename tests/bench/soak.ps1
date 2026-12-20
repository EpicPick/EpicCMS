# Windows: run against a fresh, disposable PostgreSQL database.
param(
    [Parameter(Mandatory)][string]$Database,
    [ValidateRange(1024, 65535)][int]$Port = 18088,
    [int]$Minutes = 120,
    [int]$Editors = 10,
    [int]$IntervalMs = 1000
)
$ErrorActionPreference = 'Stop'
if ($Database -notmatch '^epiccms_soak_[a-z0-9_]+$' -or $Minutes -lt 1 -or $Editors -lt 1 -or $IntervalMs -lt 1) {
    throw 'Expected a disposable epiccms_soak_* database and positive load parameters'
}
$db = [UriBuilder]$env:DATABASE_URL
if ($db.Host -notin '127.0.0.1','localhost') { throw 'Local PostgreSQL required' }
$db.Path = $Database
$env:DATABASE_URL = $db.Uri.AbsoluteUri
$env:EPICCMS_BIND = "127.0.0.1:$Port"
$env:EPICCMS_PUBLIC_URL = $env:CMS = "http://127.0.0.1:$Port"
$env:EPICCMS_STORAGE = 'memory'
$env:EPICCMS_EMBEDDED_WORKER = 'true'
$env:EPICCMS_REDIS_URL = ''
$env:EPICCMS_ASSISTANT = 'off'
$env:EPICCMS_SECRET_KEY = node -p "require('crypto').randomBytes(36).toString('base64url')"
$out = "var/$Database"
New-Item -ItemType Directory -Path $out | Out-Null
$env:BENCH_CREDENTIALS = Join-Path (Resolve-Path $out) 'credentials.json'
$exe = (Resolve-Path 'target/release/epiccms.exe').Path
try {
    # seed-demo also writes relative config files for the two demo sites.
    Push-Location $out
    try {
        & $exe seed-demo --output credentials.json *> init.log
        if ($LASTEXITCODE) { throw 'Seed failed' }
    } finally { Pop-Location }
    $api = Start-Process $exe -ArgumentList 'serve' -PassThru -NoNewWindow -RedirectStandardOutput "$out/api.log" -RedirectStandardError "$out/api.err"
    curl.exe --retry 10 --retry-connrefused --retry-delay 1 -fsS "$env:CMS/health/ready"
    if ($LASTEXITCODE -or $api.HasExited) { throw 'API unavailable' }
    $count = [Math]::Ceiling($Minutes * 60000 / $IntervalMs) + 1
    $load = Start-Process node -ArgumentList "tests/bench/save.mjs $count $IntervalMs $Editors" -PassThru -NoNewWindow -RedirectStandardOutput "$out/result.json" -RedirectStandardError "$out/load.err"
    $clock = [Diagnostics.Stopwatch]::StartNew()
    'seconds,workingSetBytes,privateBytes,peakWorkingSetBytes' | Set-Content "$out/memory.csv" -Encoding ascii
    do {
        $api.Refresh()
        if ($api.HasExited) { throw 'API stopped' }
        "$([int]$clock.Elapsed.TotalSeconds),$($api.WorkingSet64),$($api.PrivateMemorySize64),$($api.PeakWorkingSet64)" | Add-Content "$out/memory.csv" -Encoding ascii
    } until ($load.WaitForExit(10000))
    $result = Get-Content "$out/result.json" -Raw | ConvertFrom-Json
    if ($result.total -ne $count * $Editors) { throw 'Load failed, see load.err' }
    Get-Content "$out/result.json"
} finally {
    if ($load -and !$load.HasExited) { $load.Kill() }
    if ($api -and !$api.HasExited) { $api.Kill() }
    Remove-Item $env:BENCH_CREDENTIALS -ErrorAction SilentlyContinue
}
