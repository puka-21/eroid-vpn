#requires -Version 7.0
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = Split-Path -Parent $PSScriptRoot
# Reviewed against the signed 1.8.1 manifest and Gradle's published 8.9 checksums.
$inputs = @{
    'pc/bin/sing-box.exe.gz' = '94afbf751bd473e53ac9270350bb38799712737eb99872e8ac74473da7de2331'
    'pc/bin/libcronet.dll.gz' = 'af6a667fbfa368e14c67259a7cd448ab54a032b922851dc65490ca1d3641c188'
    'pc/bin/wintun.dll.gz' = '4ca7a4aaa7b0537a669f246eec079915bfb2b449238917cca32d7ff7edf18017'
    'android/app/libs/libbox.aar' = 'e5cfd79364316150acd5c9ddbb5d6d8c749f1ce4a590f9a3eaa408f949b8fd7b'
    'android/gradle/wrapper/gradle-wrapper.jar' = '498495120a03b9a6ab5d155f5de3c8f0d986a449153702fb80fc80e134484f17'
}
foreach ($name in $inputs.Keys) {
    if ((Get-FileHash -LiteralPath (Join-Path $root $name) -Algorithm SHA256).Hash -ne $inputs[$name]) {
        throw "Unexpected SHA-256 for $name. Check Git LFS and the upstream source."
    }
    Write-Output "SHA-256 OK  $name"
}
$wrapper = Get-Content -LiteralPath (Join-Path $root 'android/gradle/wrapper/gradle-wrapper.properties')
if (@($wrapper -match '^distributionSha256Sum=').Count -ne 1 -or
    'distributionSha256Sum=d725d707bfabd4dfdc958c624003b3c80accc03f7037b5122c4b1d0ef15cecab' -cnotin $wrapper) {
    throw 'Gradle distribution checksum is missing or changed.'
}
