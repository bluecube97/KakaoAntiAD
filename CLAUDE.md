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
- **카카오톡을 변조하지 않는다.** 바이너리 패치, DLL 주입, 통신 변조, APK 리패키징 금지. PC는 바깥에서 창 조작만, Android는 접근성 서비스로 화면을 읽고 덮개를 띄우는 것만.
- **남이 만든 앱은 측정에만 잠깐 쓴다.** 제품에 필요한 기능은 직접 개발한다.
- 응답과 문서는 한국어.

## 저장소 구조

```
docs/ARCHITECTURE.md        설계, 카톡 창 구조 실측, 구현 현황(§10)
docs/PHASE0.md              Android 0단계(광고 도메인 실측) 결과·도메인 분류, 재측정 절차
pc/                          Rust 워크스페이스 (Windows)
  crates/antiad-core/        판별(detect)·되돌리기(restore_plan)·상태·덤프 가림 — 순수 로직, 테스트 대상
  crates/antiad-icon/        상태 아이콘 렌더러, ICO 인코더
  crates/kakao-antiad/       트레이 상주 앱 (Win32, windows-sys)
  rules/default.toml         실행 파일에 내장되는 탐지 규칙 (형식 버전 = RULES_VERSION)
  fixtures/                  실측 창 트리 덤프 (테스트 입력)
  install.ps1                설치/제거 (패키지 모드·소스 모드)
  packaging/                 ZIP·MSI 빌드(build.ps1, WiX 5), SignPath 서명 준비(signpath/)
android/                     Gradle 프로젝트 (접근성 덮개, 시험 단계)
  core/                      광고 칸 규칙·판별 — 순수 Kotlin, JUnit 테스트 대상
  app/                       AdCoverService(접근성), OverlayController(덮개 창), MainActivity — 권한 선언 없음
  tools/devcheck.py          실기기 점검(adb): 접근성 설정 백업·켜기·되돌리기, §6.3 시험 기준 측정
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

## 자주 쓰는 명령 (android/ 에서)

```powershell
$env:JAVA_HOME = "$env:LOCALAPPDATA\Android\jdk-17"; $env:ANDROID_HOME = "$env:LOCALAPPDATA\Android\Sdk"
.\gradlew.bat :core:test :app:lintDebug :app:assembleDebug   # 테스트 18개 + lint + 디버그 APK
python -B -m unittest discover -s tools              # 점검 도구 시험 11개 (가짜 폰)
python tools\devcheck.py status                     # 폰 연결·설정·덮개 창 (명령 목록은 파일 머리말)
& "$env:ANDROID_HOME\platform-tools\adb.exe" logcat -s KakaoAntiAD
```

환경 변수는 영구 설정하지 않았다(명령마다 지정). `local.properties`는 쓰지 않는다.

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
- **긴 Python 수정 스크립트를 Bash heredoc에 넣으면 따옴표 해석 오류로 실행되지 않을 수 있다.** scratchpad에 파일로 써서 실행한다. `re.subn`에 lambda로 넘긴 대체 문자열은 `\1`이 펼쳐지지 않는다(그래서 ARCHITECTURE의 D3 행이 한 번 `\1`로 바뀌었다). 문서를 스크립트로 고친 뒤에는 결과를 grep으로 확인한다.
- **`android/gradlew`는 git에 실행 권한(100755)으로 기록돼 있어야 Linux CI에서 돈다.** Windows에서 다시 만들면 `git update-index --chmod=+x android/gradlew`.
- **적응형 아이콘에 `<monochrome>`을 넣으면 AAPT2가 그 파일을 API 33 전용으로 옮긴다.** 그래서 `mipmap-anydpi`(26~32)와 `mipmap-anydpi-v33`을 따로 둔다.
- **접근성 서비스 함정**
  - 덮개 창(`TYPE_ACCESSIBILITY_OVERLAY`)은 상태 표시줄·알림창·볼륨 창·PIP보다 위층이다. 카톡 위층 창 영역을 빼지 않으면 시계를 가리고 알림창 끌어내리기를 막는다.
  - 접근성 캐시가 켜져 있으면 창 목록이 캐시에서 온다. API 33+에서 `setCacheEnabled(false)`로 끄면 늘 새로 오고 미리 읽기도 꺼진다. API 26~32는 끌 수 없어 앞에 있는지는 루트 노드로 본다.
  - 덮개 창은 창 목록에서 제목이 비어 있다. 내가 놓은 자리와 정확히 같은 접근성 덮개만 내 것으로 본다(다른 접근성 앱 버튼은 피해야 한다).
  - 앱은 스크롤·내용 변경 이벤트를 100ms 간격으로 묶어 보낸다. 덮개가 스크롤을 늦지 않게 따라가려면 이벤트 사이에 직접 위치를 다시 읽어야 한다.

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
- **Android 방식을 접근성 덮개로 바꿨다(사용자 승인, 결정 D4).**
  - adb 실측 결과, 비즈보드는 채팅 목록 첫 항목(`talk_biz_board`, 1080×262px)이고 "이것은 광고입니다" 문구가 붙어 있다.
  - 목록 자동 스크롤로는 숨길 수 없다(제목줄이 먼저 접힘). '광고 정보' 메뉴에 숨기기는 없다.
  - 그래서 덮개로 가리고 빈 칸은 남기기로 했다(§6.2).
- **Android 시험 앱 구현·빌드 완료, 실기기 시험 전.** `android/` (core 판별 + 접근성 서비스 + 덮개 + 설정 화면). core 테스트 18개 통과, lint 경고 0, 디버그·배포판 빌드 성공.
  - 앱은 권한을 하나도 선언하지 않는다.
  - 폰 없이 코드를 점검해 실기기 전에 고쳤다(ARCHITECTURE §10 "실기기 전에 고친 것"): 덮개가 시스템 창을 가리지 않게 위 창 영역 빼기, 스크롤 중 매 프레임 따라가기, 카톡 이벤트 없이 돌아올 때 다시 덮기.
  - 실기기 점검 도구 `android/tools/devcheck.py`를 만들었다(가짜 폰 시험 11개로만 확인).
  - 독립 코드 리뷰 1회를 받고 지적을 반영했다(ARCHITECTURE §10 "리뷰 반영").
  - CI에 android 작업을 넣었다(아직 실행 안 됨).
- 개발 PC의 `%LOCALAPPDATA%\Android`에 JDK 17(Temurin 17.0.21.1), SDK(platform 36, build-tools 35/36), adb를 설치했다. Android SDK 라이선스는 설치 과정에서 동의했다.

### 다음 할 일

1. (사용자) 공개 저장소 생성 → `kakaotalk-ad-blocker`를 `main`으로 푸시 → `v0.1.0` 태그로 첫 릴리스.
   첫 Actions 실행(ci·release) 결과를 확인하고, 실패하면 고친다. 워크플로는 눈으로 다시 검토했다(아티팩트 경로와 SignPath 설정의 경로 일치, `Cargo.lock` 추적 확인).
2. (사용자) SignPath Foundation 신청 → 승인 후 secrets·vars 설정, 아티팩트 설정 등록, README의 "신청 전/심사 중" 문구 제거.
3. **Android 시험 앱 실기기 시험** (폰 USB 연결·잠금 해제 필요). `android/`에서 `python tools\devcheck.py …`:
   1. `status` → `backup`(접근성 설정 원래 값을 `%LOCALAPPDATA%\KakaoAntiAD-devcheck`에 저장. 지금까지 기록 못 함) → `install` → `enable`.
      `status`의 "보이고 터치를 받는 창" 목록으로 dumpsys 형식 가정(보임·터치 판정)이 맞는지 먼저 본다. 어긋나면 `scroll`이 안전하게 멈추기만 하므로 고친 뒤 진행한다.
   2. 카톡 채팅 탭을 열어 두고 `check`(기준 1), `scroll --mode follow` / `scroll --mode event-only`(기준 2), `leave`(기준 4), `cpu`(기준 5).
      서비스를 끈 상태의 `scroll` gfxinfo도 기준값으로 잰다(`restore` 뒤 다시 `enable`하거나 접근성 설정에서 잠깐 끄기).
      채팅방 안에서도 서비스가 카톡을 버벅이게 하지 않는지 본다(채팅방은 광고가 없지만 이벤트마다 검색이 돈다).
   3. 기준 3(터치)·6(시스템 창)은 사용자에게 직접 만져 보게 한다: 목록을 내린 채 시계·알림창 끌어내리기, 알림·볼륨 키, PIP, 제스처로 홈·최근 앱, 밤 모드 전환.
   4. 친구 탭도 `check`한다. 밤 모드 덮개 색이 카톡 배경과 맞는지 본다.
   5. 끝나면 사용자에게 계속 쓸지 묻고, 아니면 `restore --uninstall`.
   6. 설정 화면에서 켜는 실제 절차('제한된 설정' 여부)도 확인한다.
4. 시험 결과가 좋으면 Phase 3 완성으로 넘어간다.
   - 규칙 파일 분리(카톡 업데이트 대응), 지금 탭 오픈채팅 광고, 덮개 색(테마), 서명 APK
   - 배포 전 Codex 교차검증
5. Phase 2(PC hosts 옵션)는 우선순위가 낮다. 0단계 도메인 분류가 초판 후보다.

### 미확인·열린 문제

- GitHub Actions 워크플로는 아직 한 번도 실행되지 않았다(문법 검사만 통과).
- SignPath 아티팩트 설정 XML은 SignPath 쪽 검증을 받지 않았다.
- 재부팅 후 자동 실행, 광고 교체 때의 깜빡임, 125%·150% 배율, 프로모션 말풍선을 실제로 숨기는 장면, 로그아웃 때 잘못된 경고가 없는지, 첫 실행 알림 화면은 실제로 보지 못했다.
- 차단 목록 파이프라인과 PC hosts 옵션(Phase 2)은 아직 착수하지 않았다.
- 0단계에서 확정하지 못한 것:
  - 광고·추적 도메인을 막은 동안 메시지 주고받기 같은 기능 점검은 하지 않았다.
  - 유료 광고가 카카오 자체 홍보로 바뀐 원인을 가르지 못했다. 대조 시험에서도 자체 홍보가 나왔다.
  - 지금 탭의 오픈채팅 광고는 재지 못했다.
- Android 시험 앱에서 아직 모르는 것(모두 실기기 미확인):
  - `TYPE_ACCESSIBILITY_OVERLAY` 좌표가 상태 표시줄·노치 때문에 밀리지 않는지(`fitInsetsTypes=0`으로 처리)
  - 창 목록이 기대대로 오는지: 상태 표시줄이 카톡 위층 창으로 잡히는지, 헤드업 알림의 터치 영역, 알림창을 내렸을 때 카톡이 활성 창에서 빠지는지, 창 목록의 내 덮개 좌표가 내가 놓은 자리와 정확히 같아 내 것으로 알아보는지(아니면 깜빡임 — `check`가 경고한다)
  - 매 프레임 따라가기가 카톡 스크롤을 버벅이게 하지 않는지, 그래도 빠른 플링에서 광고가 얼마나 보이는지
  - 광고 칸 띠에서 시작한 스크롤이 덮개에 막히는 불편
  - 사용자 테마·밤 모드에서 덮개 색이 튀는지
  - 삼성 엣지 패널 손잡이 같은 작은 시스템 창이 광고 칸에 걸치면 그 부분이 덮이지 않는다(의도한 동작이지만 보기에 어떤지)
  - API 26~32 동작(창 목록 캐시)과 배포판(R8 축소) APK는 기기에서 돌려 보지 않았다
  - 제스처로 홈·최근 앱에 가는 동안(카톡이 포커스를 쥔 채) 덮개가 남는지, 카톡이 같은 창 안에 그리는 말풍선·시트를 덮는지, 토스트처럼 터치를 받지 않는 창은 창 목록에 오지 않아 덮일 수 있다
  - devcheck의 dumpsys 해석(창 보임·터치 판정, 창 제목 형식)은 실제 출력으로 확인하지 않았다
- ARCHITECTURE §8 D3("개인 사용 — 코드 서명·공개 배포는 범위 밖")이 SignPath 서명·공개 릴리스 계획과 어긋난다. 사용자에게 확인해 고칠 것(D3 행은 이번에 치환 오류에서 원래대로 되살리기만 했다).
