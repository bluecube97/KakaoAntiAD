<#
.SYNOPSIS
  배포 패키지(포터블 ZIP + MSI)를 만든다.

.DESCRIPTION
  테스트 → 릴리스 빌드 → pc\dist\ 에 다음을 만든다.
    KakaoAntiAD-<버전>-x64.zip   kakao-antiad.exe, install.cmd, uninstall.cmd, install.ps1,
                                 README.txt, rules.example.toml
    KakaoAntiAD-<버전>-x64.msi   사용자 단위 설치 (관리자 권한 불필요)
    SHA256SUMS.txt

  MSI에는 WiX 5가 필요하다 (6 이후 버전은 별도 EULA 동의가 필요해 5로 고정):
    dotnet tool install --global wix --version 5.0.2
    wix extension add -g WixToolset.Util.wixext/5.0.2

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File packaging\build.ps1
  powershell -ExecutionPolicy Bypass -File packaging\build.ps1 -SkipMsi
#>
param([switch]$SkipMsi)

$ErrorActionPreference = 'Stop'
$pc = Split-Path $PSScriptRoot -Parent

# 외부 명령은 종료 코드로만 판단한다. PowerShell 5.1은 표준 오류가 리디렉션된 상태에서 외부 명령이
# 표준 오류에 쓰면(cargo의 진행 메시지 등) 그것을 오류로 취급해 'Stop'에서 스크립트를 멈추기 때문이다.
function Invoke-Checked([string]$What, [scriptblock]$Command) {
    $saved = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        & $Command 2>&1 | ForEach-Object { "$_" }
        $code = $LASTEXITCODE
    }
    finally {
        $ErrorActionPreference = $saved
    }
    if ($code -ne 0) { throw "$What 실패 (exit $code)" }
}

Push-Location $pc
try {
    Invoke-Checked 'cargo test' { cargo test --locked --quiet }
    Invoke-Checked 'cargo build' { cargo build --release --locked -p kakao-antiad }

    $meta = cargo metadata --format-version 1 --no-deps 2>$null | ConvertFrom-Json
    $version = ($meta.packages | Where-Object name -eq 'kakao-antiad').version
    $exe = Join-Path $meta.target_directory 'release\kakao-antiad.exe'
    if (-not (Test-Path $exe)) { throw "빌드 결과 없음: $exe" }

    $dist = Join-Path $pc 'dist'
    $name = "KakaoAntiAD-$version-x64"
    $stage = Join-Path $dist $name
    if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
    New-Item -ItemType Directory -Force -Path $stage | Out-Null

    # ---- 포터블 ZIP ----
    Copy-Item $exe $stage
    Copy-Item (Join-Path $pc 'install.ps1') $stage
    Copy-Item (Join-Path $PSScriptRoot 'install.cmd'), (Join-Path $PSScriptRoot 'uninstall.cmd') $stage
    # 메모장 등에서 한글이 깨지지 않도록 UTF-8 BOM으로 저장한다.
    $utf8Bom = New-Object System.Text.UTF8Encoding $true
    foreach ($pair in @(@('README.txt', (Join-Path $PSScriptRoot 'README.txt')),
                        @('rules.example.toml', (Join-Path $pc 'rules\default.toml')))) {
        $text = [IO.File]::ReadAllText($pair[1], [Text.Encoding]::UTF8) -replace "`r?`n", "`r`n"
        [IO.File]::WriteAllText((Join-Path $stage $pair[0]), $text, $utf8Bom)
    }
    # 압축·해시는 .NET으로 직접 한다: 실행 환경(PowerShell 7에서 띄운 5.1 등)에 따라
    # Compress-Archive / Get-FileHash 모듈을 불러오지 못하는 경우가 있다.
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = Join-Path $dist "$name.zip"
    if (Test-Path $zip) { Remove-Item $zip }
    [IO.Compression.ZipFile]::CreateFromDirectory($stage, $zip)
    Write-Host "ZIP: $zip"

    # ---- MSI ----
    $outputs = @($zip)
    if (-not $SkipMsi) {
        $env:PATH = "$env:PATH;$env:USERPROFILE\.dotnet\tools"
        if (-not (Get-Command wix -ErrorAction SilentlyContinue)) {
            throw 'wix 명령이 없습니다. 위 설명대로 WiX 5를 설치하거나 -SkipMsi 로 ZIP만 만드세요.'
        }
        $ico = Join-Path $dist 'app.ico'
        Invoke-Checked 'icon' { cargo run --quiet --release -p antiad-icon --example ico -- $ico }
        $msi = Join-Path $dist "$name.msi"
        Invoke-Checked 'wix build' {
            wix build (Join-Path $PSScriptRoot 'kakao-antiad.wxs') -arch x64 -ext WixToolset.Util.wixext `
                -d "Version=$version" -d "ExePath=$exe" -d "IconPath=$ico" -o $msi
        }
        Remove-Item (Join-Path $dist '*.wixpdb'), $ico -ErrorAction SilentlyContinue
        Write-Host "MSI: $msi"
        $outputs += $msi
    }

    $sha = [Security.Cryptography.SHA256]::Create()
    $sums = foreach ($file in $outputs) {
        $stream = [IO.File]::OpenRead($file)
        try { $hash = -join ($sha.ComputeHash($stream) | ForEach-Object { $_.ToString('x2') }) }
        finally { $stream.Dispose() }
        '{0}  {1}' -f $hash, (Split-Path $file -Leaf)
    }
    [IO.File]::WriteAllLines((Join-Path $dist 'SHA256SUMS.txt'), [string[]]$sums)
    Write-Host 'SHA256SUMS.txt'
    $sums | ForEach-Object { Write-Host "  $_" }
}
finally {
    Pop-Location
}
