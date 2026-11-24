<#
.SYNOPSIS
  SignPath가 서명한 exe·MSI로 배포 파일을 다시 구성한다 (릴리스 워크플로가 build.ps1 다음에 호출).

.DESCRIPTION
  -SignedDir 에는 SignPath 서명 결과가 풀려 있어야 한다:
    KakaoAntiAD-<버전>-x64\kakao-antiad.exe, KakaoAntiAD-<버전>-x64.msi
  두 파일의 Authenticode 서명이 유효한지 확인한 뒤, 포터블 ZIP을 서명된 exe로 다시 만들고,
  MSI를 서명본으로 바꾸고, SHA256SUMS.txt를 다시 계산한다.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File packaging\finalize-signed.ps1 -SignedDir dist\signed -Version 0.1.0
#>
param(
    [Parameter(Mandatory = $true)][string]$SignedDir,
    [Parameter(Mandatory = $true)][string]$Version
)

$ErrorActionPreference = 'Stop'
$pc = Split-Path $PSScriptRoot -Parent
$dist = Join-Path $pc 'dist'
$name = "KakaoAntiAD-$Version-x64"
if (-not [IO.Path]::IsPathRooted($SignedDir)) { $SignedDir = Join-Path $pc $SignedDir }

$signedExe = Join-Path $SignedDir "$name\kakao-antiad.exe"
$signedMsi = Join-Path $SignedDir "$name.msi"
foreach ($file in @($signedExe, $signedMsi)) {
    if (-not (Test-Path $file)) { throw "서명된 파일이 없습니다: $file" }
    $sig = Get-AuthenticodeSignature -FilePath $file
    if ($sig.Status -ne 'Valid') { throw "서명이 유효하지 않습니다: $file ($($sig.Status))" }
    Write-Host ("서명 확인: {0} - {1}" -f (Split-Path $file -Leaf), $sig.SignerCertificate.Subject)
}

Copy-Item $signedExe (Join-Path $dist "$name\kakao-antiad.exe") -Force
Copy-Item $signedMsi (Join-Path $dist "$name.msi") -Force

Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = Join-Path $dist "$name.zip"
if (Test-Path $zip) { Remove-Item $zip }
[IO.Compression.ZipFile]::CreateFromDirectory((Join-Path $dist $name), $zip)

$sha = [Security.Cryptography.SHA256]::Create()
$sums = foreach ($file in @((Join-Path $dist "$name.zip"), (Join-Path $dist "$name.msi"))) {
    $stream = [IO.File]::OpenRead($file)
    try { $hash = -join ($sha.ComputeHash($stream) | ForEach-Object { $_.ToString('x2') }) }
    finally { $stream.Dispose() }
    '{0}  {1}' -f $hash, (Split-Path $file -Leaf)
}
[IO.File]::WriteAllLines((Join-Path $dist 'SHA256SUMS.txt'), [string[]]$sums)
$sums | ForEach-Object { Write-Host "  $_" }
