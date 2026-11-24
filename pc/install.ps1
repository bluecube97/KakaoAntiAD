<#
.SYNOPSIS
  KakaoAntiAD 설치 / 제거 (관리자 권한 불필요)

.DESCRIPTION
  두 가지 방식으로 동작한다.
  - 패키지 모드: 이 스크립트 옆에 kakao-antiad.exe가 있으면(배포 ZIP) 그 파일을 설치한다.
  - 소스 모드: 없으면(저장소 pc/ 폴더) cargo로 릴리스 빌드한 결과를 설치한다.

  설치: 실행 중인 인스턴스를 정상 종료(카톡 화면 복구) → %LOCALAPPDATA%\Programs\KakaoAntiAD 에 복사 → 실행.
        실행된 프로그램이 처음 실행이면 Windows 시작 시 자동 실행을 등록한다.
  제거: 정상 종료 → 자동 실행 해제·설정 삭제(kakao-antiad.exe --cleanup) → 설치 폴더 삭제.

  실행 중인 인스턴스가 정상 종료되지 않으면 강제로 끝내지 않고 중단한다.
  강제 종료하면 카톡 화면을 원래대로 되돌릴 프로세스가 없어지기 때문이다.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File .\install.ps1
  powershell -ExecutionPolicy Bypass -File .\install.ps1 -Uninstall
  powershell -ExecutionPolicy Bypass -File .\install.ps1 -Uninstall -Purge   # 규칙·로그·덤프까지 삭제
  -Force: UAC가 켜진 상태에서 관리자 권한으로 실행해도 진행 (권장하지 않음)
#>
param(
    [switch]$Uninstall,
    [switch]$Purge,
    [switch]$Force
)

$ErrorActionPreference = 'Stop'
$InstallDir = Join-Path $env:LOCALAPPDATA 'Programs\KakaoAntiAD'
$InstalledExe = Join-Path $InstallDir 'kakao-antiad.exe'
$RunKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$PackagedExe = Join-Path $PSScriptRoot 'kakao-antiad.exe'

# UAC가 켜진 PC에서 관리자 권한으로 실행하면 앱도 관리자 권한으로 떠서, 일반 권한인 탐색기·카톡과
# 메시지를 주고받지 못한다(트레이 재등록, 종료 요청 등). 일반 PowerShell에서 실행해야 한다.
# UAC가 꺼져 있거나 기본 Administrator 계정이면 모든 프로그램이 같은 권한이라 상관없다.
$principal = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
$elevated = $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
$uacOn = (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System' -ErrorAction SilentlyContinue).EnableLUA -ne 0
if ($elevated -and $uacOn -and -not $Force) {
    Write-Error '관리자 권한이 아닌 일반 PowerShell에서 실행해 주세요. (그래도 진행하려면 -Force)'
    exit 1
}

Add-Type -Namespace KakaoAntiAD -Name Native -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern System.IntPtr FindWindow(string cls, string title);
[DllImport("user32.dll")] public static extern bool PostMessage(System.IntPtr hwnd, uint msg, System.IntPtr w, System.IntPtr l);
'@

# 이 로그인 세션의 인스턴스만 대상으로 한다 (다른 사용자 세션의 프로세스는 건드리지 않음).
function Get-OwnInstance {
    $session = (Get-Process -Id $PID).SessionId
    Get-Process kakao-antiad -ErrorAction SilentlyContinue | Where-Object { $_.SessionId -eq $session }
}

# 실행 중인 인스턴스를 정상 종료시킨다. 앱 창에 WM_CLOSE를 보내면 앱이 카톡 화면을 되돌리고 끝난다.
# 실행 파일 위치와 무관하게 동작한다. 끝나면 $true, 시간 안에 끝나지 않으면 $false.
function Stop-KakaoAntiAD {
    if (-not (Get-OwnInstance)) { return $true }
    $WM_CLOSE = 0x0010
    $deadline = (Get-Date).AddSeconds(10)
    $requested = $false
    while ((Get-OwnInstance) -and ((Get-Date) -lt $deadline)) {
        if (-not $requested) {
            $hwnd = [KakaoAntiAD.Native]::FindWindow('KakaoAntiAD.Tray', [NullString]::Value)
            if ($hwnd -ne [IntPtr]::Zero) {
                [void][KakaoAntiAD.Native]::PostMessage($hwnd, $WM_CLOSE, [IntPtr]::Zero, [IntPtr]::Zero)
                $requested = $true
            }
        }
        Start-Sleep -Milliseconds 200
    }
    return -not (Get-OwnInstance)
}

function Stop-OrAbort([string]$What) {
    if (-not (Stop-KakaoAntiAD)) {
        Write-Error (("실행 중인 KakaoAntiAD가 종료되지 않아 {0}을(를) 중단했습니다. " -f $What) +
            '작업표시줄 숨겨진 아이콘의 메뉴에서 종료한 뒤 다시 실행해 주세요.')
        exit 1
    }
}

if ($Uninstall) {
    Stop-OrAbort '제거'
    $cleaned = $false
    if (Test-Path $InstalledExe) {
        # 자동 실행 해제와 설정 삭제는 앱이 한다 (MSI 제거와 같은 동작).
        # --cleanup을 모르는 예전 버전은 이 인자로 그냥 실행돼 버리므로 기다리는 시간을 제한한다.
        $p = Start-Process -FilePath $InstalledExe -ArgumentList '--cleanup' -PassThru
        if ($p.WaitForExit(20000)) {
            $cleaned = $p.ExitCode -eq 0
            if (-not $cleaned) { Write-Warning '정리 중 일부가 실패했습니다. 로그(%LOCALAPPDATA%\KakaoAntiAD\logs)를 확인해 주세요.' }
        }
        else {
            Stop-OrAbort '제거'
        }
    }
    if (-not $cleaned) {
        Remove-ItemProperty -Path $RunKey -Name 'KakaoAntiAD' -ErrorAction SilentlyContinue
        Remove-Item (Join-Path $env:APPDATA 'KakaoAntiAD\config.toml') -ErrorAction SilentlyContinue
    }
    if (Test-Path $InstallDir) { Remove-Item $InstallDir -Recurse -Force }
    if ($Purge) {
        foreach ($dir in @((Join-Path $env:APPDATA 'KakaoAntiAD'), (Join-Path $env:LOCALAPPDATA 'KakaoAntiAD'))) {
            if (Test-Path $dir) { Remove-Item $dir -Recurse -Force }
        }
    }
    Write-Host 'KakaoAntiAD 제거 완료'
    return
}

# 설치할 실행 파일 결정
if (Test-Path $PackagedExe) {
    $source = $PackagedExe
    Write-Host "패키지 설치: $source"
}
else {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        Write-Error '이 폴더에 kakao-antiad.exe가 없고 cargo도 없습니다. 배포 ZIP을 풀어서 실행하거나 Rust를 설치해 주세요.'
        exit 1
    }
    Push-Location $PSScriptRoot
    try {
        # cargo는 진행 메시지를 표준 오류에 쓴다. PowerShell 5.1이 이를 오류로 보고 멈추지 않도록
        # 이 구간만 'Continue'로 두고 종료 코드로 판단한다.
        $ErrorActionPreference = 'Continue'
        cargo build --release --locked -p kakao-antiad 2>&1 | ForEach-Object { "$_" }
        $code = $LASTEXITCODE
        # CARGO_TARGET_DIR 등으로 출력 위치가 바뀌어도 cargo가 알려주는 실제 위치를 쓴다.
        $targetDir = (cargo metadata --format-version 1 --no-deps 2>$null | ConvertFrom-Json).target_directory
        $ErrorActionPreference = 'Stop'
        if ($code -ne 0) { throw "cargo build 실패 (exit $code)" }
    }
    finally {
        Pop-Location
    }
    $source = Join-Path $targetDir 'release\kakao-antiad.exe'
    if (-not (Test-Path $source)) {
        Write-Error "빌드 결과를 찾지 못했습니다: $source"
        exit 1
    }
    Write-Host "소스 빌드 설치: $source"
}

Stop-OrAbort '설치'
New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
Copy-Item $source $InstalledExe -Force
Start-Process -FilePath $InstalledExe

# 실제 자동 실행 등록 상태를 확인해서 알린다 (첫 실행이면 앱이 등록한다).
Start-Sleep -Seconds 2
$run = (Get-ItemProperty -Path $RunKey -ErrorAction SilentlyContinue).KakaoAntiAD
Write-Host "설치 완료: $InstalledExe"
if ($run -and $run -like "*$InstalledExe*") {
    Write-Host 'Windows 시작 시 자동 실행: 켜짐'
}
else {
    Write-Host 'Windows 시작 시 자동 실행: 꺼짐 (작업표시줄 숨겨진 아이콘 메뉴에서 켤 수 있습니다)'
}
Write-Host '작업표시줄 숨겨진 아이콘(^)에서 상태를 확인하세요.'
