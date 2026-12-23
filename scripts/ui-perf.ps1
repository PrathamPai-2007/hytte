# Compare release builds with an isolated profile and one tracked background task.
param(
    [Parameter(Mandatory = $true)][string]$Before,
    [Parameter(Mandatory = $true)][string]$After,
    [ValidateRange(1, 10)][int]$Runs = 3,
    [ValidateRange(10, 120)][int]$SampleSeconds = 15,
    [switch]$ComparePacing
)

$ErrorActionPreference = "Stop"
$Before = (Resolve-Path -LiteralPath $Before).Path
$After = (Resolve-Path -LiteralPath $After).Path
$tempRoot = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$saved = @{
    APPDATA = $env:APPDATA
    HYTTE_INSTANCE = $env:HYTTE_INSTANCE
    HYTTE_HOLD = $env:HYTTE_HOLD
    HYTTE_PERF = $env:HYTTE_PERF
    HYTTE_PERF_LEGACY_PACING = $env:HYTTE_PERF_LEGACY_PACING
}

function Measure-Pill([string]$Exe, [string]$Build, [int]$Run, [bool]$Open) {
    $suffix = [Guid]::NewGuid().ToString("N")
    $profile = Join-Path $tempRoot "hytte-ui-$suffix"
    $env:APPDATA = $profile
    $env:HYTTE_INSTANCE = $suffix.Substring(0, 16)
    $env:HYTTE_HOLD = if ($Open) { "1" } else { $null }
    $env:HYTTE_PERF = "1"
    $env:HYTTE_PERF_LEGACY_PACING = if ($ComparePacing -and $Build -eq "before") { "1" } else { $null }
    $data = Join-Path $profile "Hytte"
    New-Item -ItemType Directory -Path $data | Out-Null
    @'
[general]
autostart = false
add_to_path = false
check_updates = false
fullscreen = "off"
finish_peek_secs = 0
start_panel = "last"
remember_panel = true
'@ | Set-Content -LiteralPath (Join-Path $data "config.toml") -Encoding ASCII
    "Home" | Set-Content -LiteralPath (Join-Path $data "panel.txt") -Encoding ASCII

    $daemon = $null
    try {
        $daemon = Start-Process -FilePath $Exe -PassThru -WindowStyle Hidden
        Start-Sleep -Seconds 2
        if ($daemon.HasExited) { throw "Benchmark daemon exited before sampling" }
        # Custom tasks stay live beyond the sample and avoid a separate polling workload.
        & $Exe set --progress 40 --label "UI performance task" --task ui-perf | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "Could not create the benchmark task" }
        Start-Sleep -Seconds 2
        $daemon.Refresh()
        $start = $daemon.TotalProcessorTime.TotalSeconds
        $watch = [Diagnostics.Stopwatch]::StartNew()
        Start-Sleep -Seconds $SampleSeconds
        $daemon.Refresh()
        $cpu = $daemon.TotalProcessorTime.TotalSeconds - $start
        $log = Join-Path $data "hytte.log"
        $frames = if (Test-Path -LiteralPath $log) {
            @(Select-String -LiteralPath $log -Pattern "perf every=" | ForEach-Object { $_.Line })
        } else { @() }
        [pscustomobject]@{
            Build = $Build
            Run = $Run
            Scene = if ($Open) { "Pinned Home with task" } else { "Collapsed with task" }
            CpuPctOneCore = [math]::Round(100 * $cpu / $watch.Elapsed.TotalSeconds, 3)
            PrivateMiB = [math]::Round($daemon.PrivateMemorySize64 / 1MB, 2)
            FrameSamples = $frames
        }
    } finally {
        if ($daemon -and -not $daemon.HasExited) {
            Stop-Process -Id $daemon.Id -Force
            $daemon.WaitForExit()
        }
        $resolved = (Resolve-Path -LiteralPath $profile).Path
        if ([IO.Path]::GetDirectoryName($resolved) -eq $tempRoot.TrimEnd('\') -and
            [IO.Path]::GetFileName($resolved) -eq "hytte-ui-$suffix") {
            Remove-Item -LiteralPath $resolved -Recurse -Force
        }
    }
}

try {
    foreach ($run in 1..$Runs) {
        foreach ($open in @($true, $false)) {
            Measure-Pill $Before "before" $run $open
            Measure-Pill $After "after" $run $open
        }
    }
} finally {
    foreach ($key in $saved.Keys) {
        [Environment]::SetEnvironmentVariable($key, $saved[$key], "Process")
    }
}
