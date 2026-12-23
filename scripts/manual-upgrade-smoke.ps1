# Exercise the same portable executable replacement documented in the manual.
param(
    [Parameter(Mandatory)][string]$Candidate,
    [Parameter(Mandatory)][string]$Tag,
    [Parameter(Mandatory)][string]$PreviousTag,
    [Parameter(Mandatory)][ValidateSet('x64', 'arm64')][string]$Arch,
    [Parameter(Mandatory)][string]$Repo,
    [Parameter(Mandatory)][string]$Registry
)
$ErrorActionPreference = 'Stop'
$Candidate = (Resolve-Path -LiteralPath $Candidate).Path
$Registry = (Resolve-Path -LiteralPath $Registry).Path
$instance = 'manual' + [guid]::NewGuid().ToString('N').Substring(0, 10)
$temp = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$root = Join-Path $temp "hytte-$instance"
$data = Join-Path $root 'Hytte'
$exe = Join-Path $root 'hytte.exe'
$saved = @{ APPDATA = $env:APPDATA; HYTTE_INSTANCE = $env:HYTTE_INSTANCE }
$proc = $null

function Invoke-Hytte([string[]]$Command) {
    $output = & $exe @Command | Out-String
    if ($LASTEXITCODE -ne 0) { throw "hytte $Command failed: $output" }
    return $output.Trim()
}

function Start-Hytte([string]$ExpectedTag) {
    $version = Invoke-Hytte @('--version')
    if ($version -ne "hytte $($ExpectedTag.Substring(1))") { throw "Unexpected executable: $version" }
    $script:proc = Start-Process -FilePath $exe -WindowStyle Hidden -PassThru
    $wait = [Diagnostics.Stopwatch]::StartNew()
    while ($wait.Elapsed.TotalSeconds -lt 20 -and -not $proc.HasExited) {
        if ([IO.Directory]::GetFiles("\\.\pipe\") -like "*-$instance") { return }
        Start-Sleep -Milliseconds 100
    }
    throw "$version did not open its isolated pipe."
}

function Stop-Hytte {
    if ($proc -and -not $proc.HasExited) {
        Stop-Process -Id $proc.Id
        if (-not $proc.WaitForExit(5000)) { throw 'Hytte did not exit.' }
    }
    $script:proc = $null
}

try {
    New-Item -ItemType Directory $data -Force | Out-Null
    $old = "hytte-$($PreviousTag.Substring(1))-$Arch.zip"
    $release = gh api "repos/$Repo/releases/tags/$PreviousTag" | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw "Could not read release $PreviousTag." }
    $asset = $release.assets | Where-Object name -eq $old
    if ($asset.digest -notmatch '^sha256:([a-f0-9]{64})$') { throw "Missing published digest for $old." }
    $digest = $Matches[1]
    gh release download $PreviousTag -R $Repo --pattern $old --dir $root
    $zip = Join-Path $root $old
    if ($LASTEXITCODE -ne 0 -or (Get-FileHash -LiteralPath $zip).Hash -ne $digest) {
        throw "Previous release archive failed verification: $old"
    }
    $previous = Join-Path $root 'previous'
    Expand-Archive -LiteralPath $zip -DestinationPath $previous
    Copy-Item -LiteralPath (Join-Path $previous 'hytte.exe') -Destination $exe
    $env:APPDATA = $root
    $env:HYTTE_INSTANCE = $instance
    $config = Join-Path $data 'config.toml'
    @'
[general]
autostart = false
add_to_path = false
check_updates = false
fullscreen = "off"

[downloads]
enabled = false

[timer.presets]
Writing = 35
'@ | Set-Content -LiteralPath $config -Encoding ASCII

    Start-Hytte $PreviousTag
    Invoke-Hytte @('pack', 'install', 'disk-space', '--source', $Registry) | Out-Null
    Invoke-Hytte @('note', '--keep', 'preserve this manual upgrade note') | Out-Null
    $jot = Join-Path $data 'jot.json'
    $wait = [Diagnostics.Stopwatch]::StartNew()
    while ($wait.Elapsed.TotalSeconds -lt 5) {
        if ((Test-Path -LiteralPath $jot) -and
            (Get-Content -LiteralPath $jot -Raw) -match 'preserve this manual upgrade note') { break }
        Start-Sleep -Milliseconds 100
    }
    Stop-Hytte
    $pack = Join-Path $data 'panes/disk-space/pane.toml'
    $oldConfig = (Get-FileHash -LiteralPath $config).Hash
    $oldPack = (Get-FileHash -LiteralPath $pack).Hash

    Copy-Item -LiteralPath $Candidate -Destination $exe -Force
    Start-Hytte $Tag
    Invoke-Hytte @('notify', 'Manual replacement smoke test') | Out-Null
    if ((Invoke-Hytte @('pack', 'list')) -notmatch 'disk-space' -or
        (Get-FileHash -LiteralPath $pack).Hash -ne $oldPack) {
        throw 'The installed pane did not survive replacement.'
    }
    if ((Get-FileHash -LiteralPath $config).Hash -ne $oldConfig -or
        (Get-Content -LiteralPath (Join-Path $data 'jot.json') -Raw) -notmatch 'preserve this manual upgrade note') {
        throw 'The previous settings, timer preset or note did not survive replacement.'
    }
    Write-Host "$Arch manual replacement from $PreviousTag to $Tag passed."
} finally {
    Stop-Hytte
    $env:APPDATA = $saved.APPDATA
    $env:HYTTE_INSTANCE = $saved.HYTTE_INSTANCE
    if (Test-Path -LiteralPath $root) {
        $resolved = (Resolve-Path -LiteralPath $root).ProviderPath
        if ($resolved -eq (Join-Path $temp "hytte-$instance")) {
            Remove-Item -LiteralPath $resolved -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
}
