# KakaoAntiAD — PC

카카오톡 PC의 하단 배너 광고와 프로모션 말풍선을 숨기고, 빈자리를 채팅 목록으로 채웁니다.
카카오톡 파일은 건드리지 않고 바깥에서 창만 조작합니다. 설계는 [`docs/ARCHITECTURE.md`](../docs/ARCHITECTURE.md)를 보세요.

## 설치 / 제거

관리자 권한은 필요 없습니다. Rust(MSVC)와 Visual Studio C++ 빌드 도구가 있어야 합니다.

```powershell
powershell -ExecutionPolicy Bypass -File .\install.ps1                      # 빌드 → 설치 → 실행
powershell -ExecutionPolicy Bypass -File .\install.ps1 -Uninstall           # 종료(화면 복구) → 자동 실행 해제 → 삭제
powershell -ExecutionPolicy Bypass -File .\install.ps1 -Uninstall -Purge    # 설정·로그까지 삭제
```

- 설치 위치: `%LOCALAPPDATA%\Programs\KakaoAntiAD\kakao-antiad.exe`
- 처음 실행할 때 Windows 시작 시 자동 실행을 등록합니다. 트레이 메뉴에서 끌 수 있습니다.

## 상태 확인

작업표시줄 숨겨진 아이콘(^)의 말풍선 아이콘으로 확인합니다.

| 아이콘 | 상태 |
|---|---|
| 초록 + 체크 | 차단 중 |
| 회색 + 점 3개 | 대기 (카카오톡 꺼짐 / 로그인 화면) |
| 진회색 + 일시정지 | 일시정지 (트레이 메뉴에서 끔) |
| 노랑 + 느낌표 | 확인 필요 (카톡 업데이트로 구조 변경 의심, 또는 창 조작 실패) |

마우스를 올리면 상태와 숨긴 광고 수가 나오고, 클릭하면 메뉴가 열립니다.

## 카톡 업데이트로 차단이 안 될 때

1. 트레이 메뉴 › **진단 덤프 저장** → 창 구조가 JSON으로 저장됩니다. 채팅방 이름 같은 창 제목은 가려집니다.
2. 덤프를 보고 [`rules/default.toml`](rules/default.toml)과 같은 형식으로 `%APPDATA%\KakaoAntiAD\rules.toml`을 만들면, 다시 빌드하지 않고 그 규칙이 적용됩니다(앱 재시작 필요).
3. 덤프를 `fixtures/`에 추가하고 테스트(`crates/antiad-core/tests/`)를 만들어 두면 회귀를 막을 수 있습니다.

## 배포 패키지 만들기

```powershell
powershell -ExecutionPolicy Bypass -File .\packaging\build.ps1           # 테스트 → 빌드 → dist\ 에 ZIP·MSI·SHA256SUMS.txt
powershell -ExecutionPolicy Bypass -File .\packaging\build.ps1 -SkipMsi  # ZIP만
```

- MSI에는 WiX 5가 필요합니다: `dotnet tool install --global wix --version 5.0.2`, `wix extension add -g WixToolset.Util.wixext/5.0.2`
- MSI는 사용자 단위 설치(관리자 권한 불필요)입니다. 설치·업그레이드·제거 때 실행 중인 앱에 종료를 요청해 카톡 화면을 되돌린 뒤 진행하고, 제거 때는 자동 실행 등록과 설정을 지웁니다(`kakao-antiad.exe --cleanup`).
- 공식 릴리스는 `v<버전>` 태그를 올리면 GitHub Actions(`.github/workflows/release.yml`)가 만듭니다. 코드 서명 설정은 [packaging/signpath/README.md](packaging/signpath/README.md)를 보세요.

## 개발

```powershell
cargo test                                                   # 판별·상태·가림·아이콘·설정 테스트
cargo run -p kakao-antiad -- --dump out.json                 # 현재 카톡 창 구조 덤프
cargo run -p antiad-icon --example preview -- preview.bmp    # 아이콘 미리보기
```

- 로그: `%LOCALAPPDATA%\KakaoAntiAD\logs\` (자세한 로그: 환경 변수 `KAKAO_ANTIAD_LOG=debug`)
- 설정: `%APPDATA%\KakaoAntiAD\config.toml`
