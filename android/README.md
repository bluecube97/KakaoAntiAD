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
adb logcat -s KakaoAntiAD    # 덮개 위치와 걸린 시간 (화면 내용은 남기지 않음)
```
