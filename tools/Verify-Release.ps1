#requires -Version 7.0
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$Directory,
    [string]$Artifact,
    [ValidatePattern('^[0-9a-f]{40}\z')]
    [string]$ExpectedCommit,
    [string]$ExpectedVersion,
    [ValidateSet('stable','rc')]
    [string]$Channel = 'stable'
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
$v = $info.version
$component = '(?:0|[1-9][0-9]{0,4})'
$pattern = "^$component\.$component\.$component"
if ($Channel -ceq 'rc') { $pattern += '-rc\.[1-9][0-9]*' }
$declared = if ($info.PSObject.Properties['channel']) { $info.channel }
            elseif ($v -ceq '1.8.1') { 'stable' } else { '' }
if ($v -cnotmatch ($pattern + '\z') -or $declared -cne $Channel -or $info.tag -cne "v$v" -or
    $info.repository -cne 'https://github.com/puka-21/eroid-vpn' -or
    $info.commit -cnotmatch '^[a-f0-9]{40}\z' -or
    ($ExpectedVersion -and $v -cne $ExpectedVersion) -or
    ($ExpectedCommit -and $info.commit -ne $ExpectedCommit)) {
    throw 'Unexpected release version, channel, repository or commit'
}
$names = @("EROID-VPN-$v.exe","EROID-VPN-$v-arm.apk","EROID-VPN-$v.apk",'SHA256SUMS.txt')
if ($Artifact) {
    if ($Artifact -cnotin $names) { throw 'Unexpected artifact name' }
    $names = @($Artifact)
}
foreach ($name in $names) {
    $file = Join-Path $directoryPath $name
    if ((Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash -ne $info.sha256.$name) {
        throw "SHA-256 mismatch for $name"
    }
    Write-Output "SHA-256 OK  $name"
}
Write-Output "Manifest signature OK  v$($info.version)  $($info.commit)"
