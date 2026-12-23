# Requires Windows and gh. The non-exportable manifest key lives in the operator's Windows account.
[CmdletBinding(DefaultParameterSetName = 'Release')]
param(
    [Parameter(Mandatory, ParameterSetName = 'Initialize')][switch]$InitializeKey,
    [Parameter(Mandatory, Position = 0, ParameterSetName = 'Release')]
    [Parameter(Mandatory, Position = 0, ParameterSetName = 'Refresh')]
    [ValidatePattern('^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$')][string]$Tag,
    [Parameter(Mandatory, ParameterSetName = 'Release')][long]$RunId,
    [Parameter(Mandatory, ParameterSetName = 'Refresh')][switch]$Refresh,
    [Parameter(ParameterSetName = 'Release')][Parameter(ParameterSetName = 'Refresh')][switch]$Publish,
    [Parameter(ParameterSetName = 'Release')][Parameter(ParameterSetName = 'Refresh')]
    [string]$OutFile = 'target/windows-update.json'
)
$ErrorActionPreference = 'Stop'
$repo = 'PrathamPai-2007/hytte'
$branch = 'update-feed'
$keyName = 'Hytte Windows Update Manifest 2026'
$pin = Join-Path (Split-Path $PSScriptRoot -Parent) 'crates/hytte/src/update-key.b64'

function Invoke-GitHub([string[]]$Arguments) {
    $result = & gh @Arguments
    if ($LASTEXITCODE -ne 0) { throw "GitHub command failed: $($Arguments[0])" }
    $result
}

function Get-UpdatePublicKey([System.Security.Cryptography.CngKey]$Key) {
    $blob = $Key.Export([System.Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob)
    [byte[]]$sec1 = @(4) + $blob[8..71]
    [Convert]::ToBase64String($sec1)
}

if ($InitializeKey -and -not [System.Security.Cryptography.CngKey]::Exists($keyName)) {
    $options = New-Object System.Security.Cryptography.CngKeyCreationParameters
    $options.KeyUsage = [System.Security.Cryptography.CngKeyUsages]::Signing
    $options.ExportPolicy = [System.Security.Cryptography.CngExportPolicies]::None
    $newKey = [System.Security.Cryptography.CngKey]::Create(
        [System.Security.Cryptography.CngAlgorithm]::ECDsaP256, $keyName, $options)
    $newKey.Dispose()
}

$key = [System.Security.Cryptography.CngKey]::Open($keyName)
$signer = $null
$temp = $null
try {
    $public = Get-UpdatePublicKey $key
    if ($InitializeKey) {
        $public
        return
    }
    if ($public -cne [IO.File]::ReadAllText($pin).Trim()) {
        throw 'The Windows signing key does not match the public key pinned in Hytte.'
    }
    $signer = New-Object System.Security.Cryptography.ECDsaCng($key)
    $signer.HashAlgorithm = [System.Security.Cryptography.CngAlgorithm]::Sha256
    $release = Invoke-GitHub @('api', "repos/$repo/releases/tags/$Tag") | ConvertFrom-Json
    if ($release.draft -or -not $release.prerelease -or $release.tag_name -cne $Tag) {
        throw 'Publish the verified draft as a GitHub pre-release before signing the feed.'
    }
    $endpoint = "repos/$repo/contents/windows.json"
    $current = $null
    $previous = $null
    if ($Publish -or $Refresh) {
        $listing = Invoke-GitHub @('api', "repos/$repo/contents?ref=$branch") | ConvertFrom-Json
        $files = @($listing | Where-Object name -CEQ 'windows.json' | ForEach-Object sha)
        if ($files.Count -eq 1) {
            $current = Invoke-GitHub @('api', "$($endpoint)?ref=$branch") | ConvertFrom-Json
            if ($current.sha -cne $files[0]) { throw 'The feed changed. Start the promotion again.' }
            $existing = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($current.content)) |
                ConvertFrom-Json
            $previousPayload = [Convert]::FromBase64String($existing.payload)
            if (-not $signer.VerifyData($previousPayload, [Convert]::FromBase64String($existing.signature))) {
                throw 'The currently published manifest signature could not be verified.'
            }
            $previous = [Text.Encoding]::UTF8.GetString($previousPayload) | ConvertFrom-Json
            if ([version]$previous.tag.Substring(1) -gt [version]$Tag.Substring(1)) {
                throw "The feed already contains a newer version: $($previous.tag)."
            }
        } elseif ($files.Count -ne 0) {
            throw 'Unexpected file list for update-feed.'
        }
    }
    if ($Refresh -and ($null -eq $previous -or $previous.tag -cne $Tag)) {
        throw 'Only the current signed version can be refreshed.'
    }

    $temp = Join-Path $env:TEMP "hytte-feed-$([Guid]::NewGuid().ToString('N'))"
    New-Item -ItemType Directory -Path $temp | Out-Null
    if (-not $Refresh) {
        $checks = Invoke-GitHub @('api', "repos/$repo/commits/$Tag/check-runs?check_name=audit") |
            ConvertFrom-Json
        if (-not ($checks.check_runs | Where-Object {
                    $_.name -ceq 'audit' -and $_.app.slug -eq 'github-actions' -and $_.conclusion -eq 'success'
                })) {
            throw "The tagged commit needs a successful dependency audit before promotion: $Tag."
        }
        $run = Invoke-GitHub @('api', "repos/$repo/actions/runs/$RunId") | ConvertFrom-Json
        if ($run.path -cne '.github/workflows/release.yml' -or $run.event -cne 'workflow_dispatch' -or
            $run.head_branch -cne 'main' -or $run.conclusion -cne 'success') {
            throw 'Use the successful release workflow run that produced and verified the draft.'
        }
        $artifacts = Join-Path $temp 'artifacts'
        Invoke-GitHub @('run', 'download', "$RunId", '--repo', $repo, '--pattern', 'manual-release-*',
            '--dir', $artifacts) | Out-Null
    }
    $digests = [ordered]@{}
    foreach ($pair in @(@('x64', 'hytte.exe'), @('arm64', 'hytte-arm64.exe'))) {
        $arch, $name = $pair
        $asset = @($release.assets | Where-Object name -CEQ $name)
        $url = "https://github.com/$repo/releases/download/$Tag/$name"
        if ($asset.Count -ne 1 -or $asset[0].browser_download_url -cne $url -or
            $asset[0].digest -cnotmatch '^sha256:[0-9a-f]{64}$') {
            throw "Missing release asset or SHA-256 digest for $name."
        }
        $path = Join-Path $temp $name
        $curlArgs = @('-q', '--fail', '--silent', '--show-error', '--location', '--proto', '=https',
            '--proto-redir', '=https', '--max-time', '120', '--max-filesize', '67108864',
            '--output', $path, $url)
        & curl.exe @curlArgs
        if ($LASTEXITCODE -ne 0) { throw "Could not download $name." }
        $digest = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
        if ("sha256:$digest" -cne $asset[0].digest) { throw "Download digest mismatch for $name." }
        if ($Refresh) {
            if ($previous.assets.$arch -cne $digest) { throw "The signed $name has changed." }
        } else {
            $built = Join-Path $artifacts "manual-release-$arch/$name"
            $builtZip = Join-Path $artifacts "manual-release-$arch/hytte-$($Tag.Substring(1))-$arch.zip"
            if (-not (Test-Path -LiteralPath $builtZip -PathType Leaf) -or
                (Get-FileHash -LiteralPath $built -Algorithm SHA256).Hash -ne $digest) {
                throw "Published $name does not match the verified build for $Tag."
            }
        }
        if ((Get-AuthenticodeSignature -LiteralPath $path).Status -ne 'NotSigned') {
            throw "Expected an unsigned executable: $name."
        }
        $digests[$arch] = $digest
    }

    $issued = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    $note = [string]$release.body
    if ($note.Length -gt 1024) { $note = $note.Substring(0, 1024) }
    $payload = [ordered]@{
        schema = 'hytte-windows-update-v1'
        tag = $Tag
        issued = $issued
        expires = $issued + (180 * 24 * 60 * 60)
        note = $note
        assets = $digests
    } | ConvertTo-Json -Compress
    $bytes = [Text.Encoding]::UTF8.GetBytes($payload)
    $signature = $signer.SignData($bytes)
    if ($signature.Length -ne 64 -or -not $signer.VerifyData($bytes, $signature)) {
        throw 'The signature failed validation.'
    }
    $document = [ordered]@{
        payload = [Convert]::ToBase64String($bytes)
        signature = [Convert]::ToBase64String($signature)
    } | ConvertTo-Json -Compress
    $local = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutFile)
    $null = [IO.Directory]::CreateDirectory((Split-Path $local -Parent))
    [IO.File]::WriteAllText($local, $document + [Environment]::NewLine)
    Write-Host "Signed $Tag update manifest at $local."

    if ($Publish) {
        $publishArgs = @('api', '--method', 'PUT', $endpoint, '-f', "branch=$branch",
            '-f', "message=Publish Hytte update manifest for $Tag",
            '-f', "content=$([Convert]::ToBase64String([IO.File]::ReadAllBytes($local)))")
        if ($null -ne $current) {
            $publishArgs += @('-f', "sha=$($current.sha)")
        }
        Invoke-GitHub $publishArgs | Out-Null
        Write-Host "Published the signed feed for $Tag."
    }
} finally {
    if ($null -ne $signer) { $signer.Dispose() }
    $key.Dispose()
    if ($null -ne $temp) {
        $resolved = (Resolve-Path -LiteralPath $temp).ProviderPath
        $expectedParent = (Resolve-Path -LiteralPath $env:TEMP).ProviderPath.TrimEnd('\')
        if ((Split-Path $resolved -Parent).TrimEnd('\') -eq $expectedParent -and
            (Split-Path $resolved -Leaf) -match '^hytte-feed-[0-9a-f]{32}$') {
            Remove-Item -LiteralPath $resolved -Recurse -Force
        }
    }
}
