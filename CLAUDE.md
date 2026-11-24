# KakaoAntiAD — 작업 안내 (Claude용)

카카오톡 PC(Windows)·Android 광고 차단 프로젝트. 설계·실측·구현 현황의 원본은 [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)(§10 구현 현황)이다.

## 세션 시작 시

1. 아래 **인수인계** 절을 먼저 읽는다.
2. `git status --short --branch`와 `git log --oneline -8`로 실제 상태가 인수인계와 맞는지 확인한다. 다르면 git이 맞다.
3. 이어서 할 일은 인수인계의 "다음 할 일" 순서를 따른다. 사용자가 다른 지시를 하면 그것을 따른다.

## 단위 작업이 끝날 때 (필수)

단위 작업 = 사용자에게 결과를 보고하는 한 덩어리(기능 하나, 리뷰 반영 한 번, 패키징 한 번 등).

1. 아래 **인수인계** 절을 갱신한다: 마지막 갱신 날짜, 현재 상태, 다음 할 일, 미확인·주의.
   완료된 항목은 "다음 할 일"에서 지우고, 새로 알게 된 함정은 "주의할 점"에 옮겨 적는다.
2. 구현 현황이 바뀌었으면 `docs/ARCHITECTURE.md` §10도 갱신한다.
3. 이 갱신을 그 작업의 커밋에 함께 넣는다. 인수인계만 바뀌었으면 `docs: 인수인계 갱신` 커밋으로 남긴다.

## 작업 원칙 (사용자와 합의한 것)

- **설계 먼저.** 새 기능은 기술 선택·구조를 먼저 제시하고 사용자 확인 후 구현한다.
- **기술은 적합성으로 고른다.** "설치돼 있어서"는 선택 근거가 아니다.
- **패키징·배포 전 교차검증.** Codex(Orca 워커, `orchestration` 스킬)에게 읽기 전용 리뷰를 맡기고, 지적을 반영한 뒤 진행한다. Codex가 사용 한도에 걸리면 즉시 사용자에게 알린다(초기화 쿠폰 있음).
- **git:** 작업 단위별 커밋(`type(scope): 한국어 요약`, 본문에 이유, 끝에 `Co-Authored-By` 트레일러). 원격 저장소 생성·푸시·태그는 사용자가 한다. 커밋 서명은 하지 않는다.
- **카카오톡을 변조하지 않는다.** 바이너리 패치, DLL 주입, 통신 변조, APK 리패키징 금지. PC는 바깥에서 창 조작만, Android는 DNS 필터만.
- 응답과 문서는 한국어.

## 저장소 구조

```
docs/ARCHITECTURE.md        설계, 카톡 창 구조 실측, 구현 현황(§10)
docs/PHASE0.md              Android 0단계(광고 도메인 실측) — 사용자가 폰에서 따라 할 절차·기록 양식
pc/                          Rust 워크스페이스 (Windows)
  crates/antiad-core/        판별(detect)·되돌리기(restore_plan)·상태·덤프 가림 — 순수 로직, 테스트 대상
  crates/antiad-icon/        상태 아이콘 렌더러, ICO 인코더
  crates/kakao-antiad/       트레이 상주 앱 (Win32, windows-sys)
  rules/default.toml         실행 파일에 내장되는 탐지 규칙 (형식 버전 = RULES_VERSION)
  fixtures/                  실측 창 트리 덤프 (테스트 입력)
  install.ps1                설치/제거 (패키지 모드·소스 모드)
  packaging/                 ZIP·MSI 빌드(build.ps1, WiX 5), SignPath 서명 준비(signpath/)
.github/workflows/           ci.yml (fmt·clippy·test), release.yml (v 태그 → 빌드 → 서명 → 릴리스)
```

## 자주 쓰는 명령 (pc/ 에서)

```powershell
cargo test                                             # 55개 (판별·되돌리기·상태·가림·규칙·아이콘·설정)
cargo clippy --all-targets -- -D warnings; cargo fmt --check
cargo run -p kakao-antiad -- --dump out.json           # 실행 중인 카톡 창 구조 덤프 (제목 가림)
powershell -ExecutionPolicy Bypass -File .\install.ps1               # 빌드 후 이 PC에 설치
powershell -ExecutionPolicy Bypass -File .\packaging\build.ps1       # dist\ 에 ZIP·MSI·SHA256SUMS
```

MSI 빌드에는 WiX 5.0.2(`dotnet tool install --global wix --version 5.0.2`, `wix extension add -g WixToolset.Util.wixext/5.0.2`)가 필요하다. 6 이상은 EULA 동의 절차가 있어 쓰지 않는다.

## 주의할 점 (겪어 본 함정)

- **실행 중인 설치본이 사용자의 실제 카톡에 붙어 있다.** 테스트로 `--quit`·재설치하면 사용자 화면이 바뀐다. 강제 종료(`taskkill /f`, `Stop-Process`)하면 카톡 화면을 되돌릴 프로세스가 없어지므로 쓰지 않는다. 종료는 `--quit` 또는 `WM_CLOSE`.
- **카톡은 `WM_SIZE`·프레임 갱신으로 레이아웃을 다시 잡지 않는다.** 실제 창 크기가 바뀔 때만, 그것도 보이는 뷰만 다시 잡는다. 그래서 되돌리기는 `restore_plan`이 직접 계산한다.
- **되돌리기는 비동기 경쟁을 전제로 한다.** 끄기·종료 때 이번 실행이 건드린 창을 원래 상태로 한 번 더 지정하는 보정 동작을 지운 리팩터링은 회귀다(픽스처 테스트가 잡는다).
- **규칙 형식을 바꾸면 `RULES_VERSION`과 `rules/default.toml`의 `version`을 함께 올린다.**
- **픽스처는 잠금 모드 상태로 캡처한 것이다**(26.10.0.5364, 콘텐츠 뷰 top=104). 잠금 해제 상태에서는 top=134.
- **한글이 든 `.ps1`은 UTF-8 BOM + CRLF로 저장한다.** PowerShell 5.1이 BOM 없는 UTF-8을 ANSI로 읽는다. `.gitattributes`가 `.ps1`·`.cmd`를 CRLF로 체크아웃한다.
- **bash에서 띄운 PowerShell 5.1은 기본 모듈을 못 불러올 수 있다**(PowerShell 7 모듈 경로를 물려받음 → `Get-FileHash`, `Get-AuthenticodeSignature` 등 실패). 빌드 스크립트는 .NET API를 직접 쓴다. 외부 명령의 stderr 출력도 5.1에서 오류로 취급되므로 `Invoke-Checked`처럼 종료 코드로 판단한다.
- **WXS(XML) 주석에 `--`를 쓰면 안 된다.** 파일과 HKCU 키 경로를 함께 가진 MSI 구성 요소는 GUID를 고정해야 한다(바꾸지 말 것).
- **Orca 워커에 긴 지시를 보내면 입력란에 붙여넣기만 되고 전송되지 않을 수 있다.** `worker-show`가 `start_unknown`이면 `worker-read`로 확인 후 `orca terminal send --enter`로 전송한다.
- **adb로 사용자 폰을 조작할 때**
  - 폰은 사용자가 쓰는 중일 수 있다. 화면을 누르기 직전마다 앞에 떠 있는 앱 패키지를 확인한다.
  - PIP 창은 uiautomator 덤프에 나오지 않는다. `dumpsys window windows`의 `mWindowingMode=pinned` 영역을 피해서 누른다.
  - `uiautomator dump`는 `/sdcard/window_dump.xml`에 채팅 미리보기를 남긴다. 끝나면 지운다.
  - Git Bash에서 `adb shell`에 `/sdcard/...` 경로를 넘기면 Windows 경로로 바뀐다. `MSYS_NO_PATHCONV=1`을 붙인다.
- **PowerShell에서 `git commit -F -`에 here-string을 넘기면 경로 인자로 해석된다.** 여러 줄 커밋 메시지는 Bash heredoc으로 넘긴다.

## 인수인계

**마지막 갱신: 2026-11-24**

### 현재 상태

- **PC v0.1.0 완료.**
  - 광고 팝업·광고 자리 숨김, 콘텐츠 확장, 끄기·종료 시 복구, 트레이 상태 표시, 자동 실행(첫 실행 알림), 진단 덤프를 구현했다.
  - Codex 교차검증 지적 14건을 반영했다.
  - MSI·ZIP 패키징을 만들고, 개발 PC에서 설치·제거·업그레이드를 실제로 확인했다.
- 개발 PC에는 최신 MSI가 설치되어 실행 중이다.
- 커밋은 브랜치 `kakaotalk-ad-blocker`에 있다. 원격 저장소는 아직 없다(사용자가 만들고 푸시할 예정).
- **코드 서명:** SignPath Foundation 무료 오픈소스 서명을 쓰기로 했다. 워크플로·아티팩트 설정·README 정책 문구까지 준비했다(`pc/packaging/signpath/README.md`).
- **Android 0단계 완료: DNS로는 비즈보드 칸을 없앨 수 없다(§6.1 실패 기준 해당).**
  - 사용자 폰(Galaxy S23, Android 16, 카톡 26.10.1)에서 Rethink를 adb로 조작해 쟀다.
  - 광고·추적 도메인 20개를 카톡에만 막아도 9번의 재실행 내내 광고 칸이 남았다.
  - 광고 칸 내용은 `katalk.kakao.com`(핵심 API)이나 메시지 연결(IP 직접)로 오고, 이미지는 공용 CDN에서 온다.
  - 결과·도메인 분류는 `docs/PHASE0.md`. 측정 후 Rethink와 규칙은 모두 지우고 폰 설정을 되돌렸다.
- 사용자는 "남의 앱은 측정에만 잠깐 쓰고, 필요한 기능은 직접 개발"을 원한다.
- 이 PC에는 adb(`%LOCALAPPDATA%\Android\Sdk\platform-tools`)만 있고 JDK·Android SDK는 없다.

### 다음 할 일

1. (사용자) 공개 저장소 생성 → `kakaotalk-ad-blocker`를 `main`으로 푸시 → `v0.1.0` 태그로 첫 릴리스.
   첫 Actions 실행(ci·release) 결과를 확인하고, 실패하면 고친다. 워크플로는 눈으로 다시 검토했다(아티팩트 경로와 SignPath 설정의 경로 일치, `Cargo.lock` 추적 확인).
2. (사용자) SignPath Foundation 신청 → 승인 후 secrets·vars 설정, 아티팩트 설정 등록, README의 "신청 전/심사 중" 문구 제거.
3. **(사용자 결정) Android 방향:** 0단계 결과로 DNS 필터 앱은 광고 칸을 못 없앤다. 다음 중 하나를 정해야 한다.
   - 범위 축소: 추적 차단만 하는 앱
   - 다른 수단 검토
   - Android 중단
   결정 전에는 Phase 3에 착수하지 않는다. 착수한다면 앱 구조 설계를 먼저 보인다(JDK 17+·Android SDK 설치 필요).
4. Phase 2(차단 목록·PC hosts 옵션)는 Android 방향이 정해진 뒤 다시 본다. 0단계 도메인 분류는 그때 `blocklist/domains.toml`로 옮긴다.

### 미확인·열린 문제

- GitHub Actions 워크플로는 아직 한 번도 실행되지 않았다(문법 검사만 통과).
- SignPath 아티팩트 설정 XML은 SignPath 쪽 검증을 받지 않았다.
- 재부팅 후 자동 실행, 광고 교체 때의 깜빡임, 125%·150% 배율, 프로모션 말풍선을 실제로 숨기는 장면, 로그아웃 때 잘못된 경고가 없는지, 첫 실행 알림 화면은 실제로 보지 못했다.
- 차단 목록 파이프라인과 PC hosts 옵션(Phase 2)은 아직 착수하지 않았다.
- 0단계에서 확정하지 못한 것:
  - 광고·추적 도메인을 막은 동안 메시지 주고받기 같은 기능 점검은 하지 않았다.
  - 유료 광고가 카카오 자체 홍보로 바뀐 원인을 가르지 못했다. 대조 시험에서도 자체 홍보가 나왔다.
  - 지금 탭의 오픈채팅 광고는 재지 못했다.
