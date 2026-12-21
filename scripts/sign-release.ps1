param(
    [Parameter(Mandatory = $true, Position = 0)][string]$X64,
    [Parameter(Mandatory = $true, Position = 1)][string]$Arm64
)
$ErrorActionPreference = 'Stop'
if (-not $env:HYTTE_SIGNING_PFX -or -not $env:HYTTE_SIGNING_PASSWORD -or -not $env:HYTTE_SIGNING_TIMESTAMP) {
    throw 'Configure the signing PFX, its password, and the timestamp server.'
}
$pfxPath = Join-Path $env:RUNNER_TEMP ("hytte-signing-" + [guid]::NewGuid().ToString('N') + ".pfx")
$existing = @(Get-ChildItem Cert:\CurrentUser\My | ForEach-Object Thumbprint)
$imported = @()
$sha = [System.Security.Cryptography.SHA256]::Create()
try {
    [IO.File]::WriteAllBytes($pfxPath, [Convert]::FromBase64String($env:HYTTE_SIGNING_PFX))
    $password = ConvertTo-SecureString $env:HYTTE_SIGNING_PASSWORD -AsPlainText -Force
    $imported = @(Import-PfxCertificate -FilePath $pfxPath -CertStoreLocation Cert:\CurrentUser\My -Password $password)
    $cert = $imported | Where-Object {
        $_.HasPrivateKey -and [Convert]::ToHexString($sha.ComputeHash($_.RawData)) -eq $env:HYTTE_SIGNER_SHA256
    } | Select-Object -First 1
    if (-not $cert) {
        throw 'Release signing certificate does not match the fingerprint built into Hytte.'
    }
    foreach ($file in @($X64, $Arm64)) {
        $result = Set-AuthenticodeSignature -LiteralPath $file -Certificate $cert -HashAlgorithm SHA256 -TimestampServer $env:HYTTE_SIGNING_TIMESTAMP
        if ($result.Status -ne 'Valid' -or -not $result.TimeStamperCertificate) {
            throw "Signing did not produce a valid timestamped signature for $file."
        }
    }
} finally {
    $sha.Dispose()
    Remove-Item -LiteralPath $pfxPath -Force -ErrorAction SilentlyContinue
    foreach ($cert in $imported) {
        if ($cert.Thumbprint -notin $existing) {
            Remove-Item -LiteralPath "Cert:\CurrentUser\My\$($cert.Thumbprint)" -DeleteKey -Force -ErrorAction SilentlyContinue
        }
    }
}
