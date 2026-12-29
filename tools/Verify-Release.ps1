#requires -Version 7.0
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$Directory,
    [ValidateSet('EROID-VPN-1.5.0.exe','EROID-VPN-1.5.0-arm.apk','EROID-VPN-1.5.0.apk','SHA256SUMS.txt')]
    [string]$Artifact
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
Add-Type -AssemblyName System.Security.Cryptography.Pkcs

$directoryPath = (Resolve-Path -LiteralPath $Directory).ProviderPath
$expectedSigner = '42E232642B036DBDBB13CAEEF207E882441F7C3FB9C843AE409834DB9F3405A1'
$content = [IO.File]::ReadAllBytes((Join-Path $directoryPath 'BUILD-INFO.json'))
$signature = [IO.File]::ReadAllBytes((Join-Path $directoryPath 'BUILD-INFO.p7s'))
$cms = [Security.Cryptography.Pkcs.SignedCms]::new([Security.Cryptography.Pkcs.ContentInfo]::new($content), $true)
$cms.Decode($signature)
if ($cms.SignerInfos.Count -ne 1 -or $null -eq $cms.SignerInfos[0].Certificate -or
    $cms.SignerInfos[0].Certificate.GetCertHashString('SHA256') -ne $expectedSigner) {
    throw 'Unexpected manifest signer'
}
# The certificate is pinned above. No change to local trust stores is needed.
$cms.CheckSignature($true)
$mobileSignature = Join-Path $directoryPath 'BUILD-INFO.sig'
if (Test-Path -LiteralPath $mobileSignature) {
    $rsa = [Security.Cryptography.X509Certificates.RSACertificateExtensions]::GetRSAPublicKey($cms.SignerInfos[0].Certificate)
    try {
        $mobile = [IO.File]::ReadAllBytes($mobileSignature)
        if (-not $rsa.VerifyData($content,$mobile,[Security.Cryptography.HashAlgorithmName]::SHA256,[Security.Cryptography.RSASignaturePadding]::Pkcs1)) {
            throw 'Invalid mobile update signature'
        }
    } finally { $rsa.Dispose() }
} elseif (-not $Artifact) { throw 'Missing BUILD-INFO.sig' }
$info = [Text.Encoding]::UTF8.GetString($content) | ConvertFrom-Json
if ($info.version -ne '1.5.0' -or $info.commit -notmatch '^[a-f0-9]{40}$') {
    throw 'Invalid release metadata'
}
$names = @('EROID-VPN-1.5.0.exe','EROID-VPN-1.5.0-arm.apk','EROID-VPN-1.5.0.apk','SHA256SUMS.txt')
if ($Artifact) { $names = @($Artifact) }
foreach ($name in $names) {
    $file = Join-Path $directoryPath $name
    if ((Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash -ne $info.sha256.$name) {
        throw "SHA-256 mismatch for $name"
    }
    Write-Output "SHA-256 OK  $name"
}
Write-Output "Manifest signature OK  v$($info.version)  $($info.commit)"
