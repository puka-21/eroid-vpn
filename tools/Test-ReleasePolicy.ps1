#requires -Version 7.3
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$verify = Join-Path $PSScriptRoot 'Verify-Release.ps1'
$base = Join-Path $PSScriptRoot '../tests/fixtures/v1.8.1'
$commit = '8f12a850696459e5876fa71d4a7e3389e3ec343c'
$sample = @{ Directory = $base; Artifact = 'SHA256SUMS.txt'; ExpectedVersion = '1.8.1'; ExpectedCommit = $commit }
& $verify @sample

function Assert-ReleaseRejected($change) {
    $test = $sample.Clone()
    foreach ($key in $change.Keys) { $test[$key] = $change[$key] }
    try { & $verify @test | Out-Null } catch { return }
    throw "Accepted unexpected release metadata ($($change.Keys -join ', '))"
}
Assert-ReleaseRejected @{ Channel = 'rc' }
Assert-ReleaseRejected @{ ExpectedVersion = '1.8.1-rc.1' }
Assert-ReleaseRejected @{ ExpectedCommit = ('0' * 40) }
Assert-ReleaseRejected @{ Artifact = '../SHA256SUMS.txt' }

$temp = [IO.Directory]::CreateTempSubdirectory('eroid-verification-')
try {
    foreach ($name in 'BUILD-INFO.json','BUILD-INFO.p7s','BUILD-INFO.sig','SHA256SUMS.txt') {
        Copy-Item -Path (Join-Path $base '*') -Destination $temp.FullName -Force
        $file = Join-Path $temp.FullName $name
        $bytes = [IO.File]::ReadAllBytes($file)
        $bytes[0] = $bytes[0] -bxor 1
        [IO.File]::WriteAllBytes($file, $bytes)
        Assert-ReleaseRejected @{ Directory = $temp.FullName }
    }
} finally {
    foreach ($name in 'BUILD-INFO.json','BUILD-INFO.p7s','BUILD-INFO.sig','SHA256SUMS.txt') {
        [IO.File]::Delete((Join-Path $temp.FullName $name))
    }
    $temp.Delete()
}
Write-Output 'Release policy checks passed'
