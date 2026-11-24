# KakaoAntiAD — Android (시험 단계)

카카오톡 채팅·친구 목록 위쪽의 비즈보드 광고 칸을 접근성 서비스로 찾아 덮개로 가립니다. 빈 자리는 남습니다.
카카오톡 앱과 통신은 건드리지 않습니다. 앱은 권한을 하나도 선언하지 않습니다(인터넷 권한 없음).
설계는 [`docs/ARCHITECTURE.md`](../docs/ARCHITECTURE.md) §6.2를 보세요.

## 빌드

JDK 17과 Android SDK(platform 36)가 필요합니다. 이 저장소의 개발 PC에서는 `%LOCALAPPDATA%\Android` 아래에 있습니다.

```powershell
$env:JAVA_HOME = "$env:LOCALAPPDATA\Android\jdk-17"
$env:ANDROID_HOME = "$env:LOCALAPPDATA\Android\Sdk"
.\gradlew.bat :core:test :app:assembleDebug     # 판별 로직 테스트 + 디버그 APK
```

결과물: `app/build/outputs/apk/debug/app-debug.apk`

## 설치·켜기

```powershell
adb install -r app\build\outputs\apk\debug\app-debug.apk
```

폰에서 설정 › 접근성 › 설치된 앱 › **KakaoAntiAD 광고 가리기**를 켭니다.
'제한된 설정' 안내가 나오면 설정 › 애플리케이션 › KakaoAntiAD › ⋮ › **제한된 설정 허용**을 한 번 한 뒤 다시 켭니다.

## 확인

```powershell
adb logcat -s KakaoAntiAD    # 덮개 켜짐·꺼짐, 카톡 위에 뜬 창 영역 (화면 내용은 남기지 않음)
```

디버그 빌드는 덮개가 바뀔 때마다 위치와 걸린 시간, 스크롤이 멈출 때마다 따라가기 통계(`track`)도 남깁니다.
스크롤 따라가기(광고 칸이 움직이는 동안 매 프레임 위치를 다시 읽기)는 디버그 빌드에서 끄고 켤 수 있습니다(비교 시험용).

```powershell
adb shell am broadcast -a io.github.bluecube97.kakaoantiad.DEBUG -p io.github.bluecube97.kakaoantiad --ez follow_scroll false
```

## 실기기 점검 (`tools/devcheck.py`)

접근성 설정 백업·켜기·되돌리기와 [`docs/ARCHITECTURE.md`](../docs/ARCHITECTURE.md) §6.3 시험 기준 측정을 adb로 합니다.
Python 3.9+ 표준 라이브러리만 씁니다. 화면을 누르지 않고(목록 스와이프·홈 키만), 전체 화면 캡처를 파일로 남기지 않습니다.

```powershell
python tools/devcheck.py status                 # 연결·버전·설정·앞에 있는 앱·덮개 창
python tools/devcheck.py backup                 # 접근성 설정 원래 값 저장 (%LOCALAPPDATA%\KakaoAntiAD-devcheck, 기기별)
python tools/devcheck.py install                # 디버그 APK 설치
python tools/devcheck.py enable                 # 서비스 켜기 (기존 목록에 덧붙임)
python tools/devcheck.py check                  # 카톡 채팅 탭에서: 덮개 위치·광고 칸 색
python tools/devcheck.py scroll --mode follow   # 스크롤 따라가기 통계·카톡 프레임 지연 (event-only와 비교)
python tools/devcheck.py leave                  # 홈으로 나갔다 돌아올 때 덮개
python tools/devcheck.py cpu                    # CPU 사용
python tools/devcheck.py restore --uninstall    # 접근성 설정 되돌리기, 앱 삭제
```

스와이프 직전마다 앞에 있는 앱이 카톡인지, 스와이프할 줄에 다른 창(PIP·대화 버블·팝업)이 없는지 확인하고, 아니면 멈춥니다.
시험 중에 다른 접근성 설정이 바뀌었으면 `restore`가 멈추고 `--exact`(백업대로) 또는 `--remove-only`(이 앱만 빼기)를 고르게 합니다.
도구 자체의 시험: `python -B -m unittest discover -s tools`
