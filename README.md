# KakaoAntiAD

카카오톡 PC의 하단 배너 광고와 프로모션 말풍선을 숨기고, 빈자리를 채팅 목록으로 채우는 Windows 트레이 프로그램입니다.

> 카카오와 관련 없는 비공식 개인 프로젝트입니다. 사용에 따른 책임은 사용자에게 있습니다.

- **카카오톡을 건드리지 않습니다.** 프로그램 파일 수정, DLL 주입, 통신 변조 없이, 바깥에서 광고 창만 숨깁니다.
- **원래대로 돌아옵니다.** 차단을 끄거나 프로그램을 종료하면 카카오톡 화면이 원래 모양으로 돌아옵니다.
- **가볍습니다.** 단일 실행 파일(약 1.4MB), 메모리 약 7MB, 관리자 권한 불필요.
- **업데이트에 대응합니다.** 카카오톡 화면 구조가 바뀌면 트레이 아이콘이 "확인 필요"로 바뀌고, 다시 빌드하지 않고 규칙 파일로 대응할 수 있습니다.

확인한 환경: Windows 11, 카카오톡 PC 26.10.0.5364.

## 설치

[Releases](../../releases)에서 받습니다.

| 파일 | 설치 | 제거 |
|---|---|---|
| `KakaoAntiAD-<버전>-x64.msi` | 더블클릭 | Windows 설정 › 앱 › 설치된 앱 › KakaoAntiAD |
| `KakaoAntiAD-<버전>-x64.zip` | 압축을 풀고 `install.cmd` 실행 | 같은 폴더의 `uninstall.cmd` |

- 설치하면 바로 실행되고, 처음 실행할 때 "Windows 시작 시 실행"을 켭니다. 켰다는 알림이 뜨며, 트레이 메뉴에서 끌 수 있습니다.
- 받은 파일은 같이 올라온 `SHA256SUMS.txt`로 확인할 수 있습니다.

## 사용

작업표시줄의 숨겨진 아이콘(^)에 있는 말풍선 아이콘으로 동작 여부를 확인합니다.

| 아이콘 | 상태 |
|---|---|
| 초록 + 체크 | 차단 중 |
| 회색 + 점 3개 | 대기 (카카오톡 꺼짐 / 로그인 화면) |
| 진회색 + 일시정지 | 일시정지 (메뉴에서 끔) |
| 노랑 + 느낌표 | 확인 필요 (카카오톡 업데이트로 구조 변경 의심) |

메뉴에서 차단 켜기/끄기, 프로모션 말풍선 숨기기, Windows 시작 시 실행, 진단 덤프 저장, 로그 폴더 열기, 종료를 할 수 있습니다.
카카오톡 업데이트로 차단이 안 되면 [pc/README.md](pc/README.md#카톡-업데이트로-차단이-안-될-때)를 보세요.

## 개인정보

이 프로그램은 네트워크 통신을 하지 않습니다. 설정·로그·진단 덤프는 모두 이 PC에만 저장되며, 진단 덤프에서는 채팅방 이름 같은 창 제목을 가립니다.

## 코드 서명 정책 (Code signing policy)

릴리스 파일(실행 파일·MSI)은 [SignPath Foundation](https://signpath.org)의 오픈소스 무료 코드 서명을 받도록 준비되어 있습니다.
**현재 신청 전/심사 중이며, 그 전까지의 릴리스 파일은 서명되어 있지 않습니다** (설치할 때 Windows SmartScreen 경고가 뜰 수 있습니다).

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org)

- Committers and reviewers: [bluecube97](https://github.com/bluecube97)
- Approvers: [bluecube97](https://github.com/bluecube97)
- 서명 대상은 이 저장소의 소스를 GitHub Actions(GitHub 호스팅 러너)에서 빌드한 결과물뿐이며, 릴리스마다 승인자가 수동으로 승인합니다. 빌드 과정은 [.github/workflows/release.yml](.github/workflows/release.yml)에 있습니다.
- Privacy: This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.

## 직접 빌드

Windows, Rust(MSVC), Visual Studio C++ 빌드 도구가 필요합니다.

```powershell
cd pc
cargo test
powershell -ExecutionPolicy Bypass -File .\install.ps1          # 빌드 후 이 PC에 설치
powershell -ExecutionPolicy Bypass -File .\packaging\build.ps1  # 배포 파일(ZIP·MSI) 만들기 — MSI는 WiX 5 필요
```

## 문서

- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md): 설계, 카카오톡 창 구조 실측, 구현 현황
- [pc/README.md](pc/README.md): PC 프로그램 설치·개발 안내

## 라이선스

[MIT](LICENSE)
