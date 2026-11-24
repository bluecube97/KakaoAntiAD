KakaoAntiAD - 카카오톡 PC 광고 차단
====================================

카카오톡 PC의 하단 배너 광고와 프로모션 말풍선을 숨기고, 빈자리를 채팅 목록으로 채웁니다.
카카오톡 파일은 건드리지 않고 바깥에서 창만 조작합니다. 관리자 권한은 필요 없습니다.
확인한 카카오톡 버전: 26.10.0.5364


설치
----
방법 1) MSI: KakaoAntiAD-<버전>-x64.msi 를 더블클릭합니다.
        제거는 Windows 설정 > 앱 > 설치된 앱 > KakaoAntiAD 에서 합니다.
방법 2) ZIP: 압축을 풀고 install.cmd 를 더블클릭합니다.
        제거는 같은 폴더의 uninstall.cmd 를 실행합니다.

두 방법 모두 %LOCALAPPDATA%\Programs\KakaoAntiAD 에 설치되고 바로 실행됩니다.
처음 실행할 때 "Windows 시작 시 실행"이 켜집니다 (트레이 메뉴에서 끌 수 있음).

서명되지 않은 프로그램이라 처음 실행할 때 Windows SmartScreen 경고가 뜰 수 있습니다.
"추가 정보" > "실행"을 누르면 됩니다.


동작 확인
---------
작업표시줄 오른쪽 "숨겨진 아이콘 표시(^)"에 말풍선 아이콘이 있습니다.

  초록 + 체크        차단 중
  회색 + 점 3개      대기 (카카오톡이 꺼져 있거나 로그인 화면)
  진회색 + 일시정지  일시정지 (메뉴에서 끔)
  노랑 + 느낌표      확인 필요 (카카오톡 업데이트로 화면 구조가 바뀐 것 같음)

마우스를 올리면 상태와 숨긴 광고 수가 나오고, 클릭하면 메뉴가 열립니다.
메뉴: 광고 차단 켜기 / 프로모션 말풍선 숨기기 / Windows 시작 시 실행 / 진단 덤프 저장 / 로그 폴더 열기 / 종료

차단을 끄거나 종료하면 카카오톡 화면은 원래대로 돌아옵니다.


카카오톡 업데이트로 차단이 안 될 때
-----------------------------------
1. 트레이 메뉴 > "진단 덤프 저장"으로 창 구조를 저장합니다 (채팅방 이름 같은 창 제목은 가려집니다).
2. rules.example.toml 을 참고해 %APPDATA%\KakaoAntiAD\rules.toml 을 만들면,
   프로그램을 다시 받지 않고 그 규칙이 적용됩니다 (프로그램 재시작 필요).


파일 위치
---------
  프로그램  %LOCALAPPDATA%\Programs\KakaoAntiAD\kakao-antiad.exe
  설정      %APPDATA%\KakaoAntiAD\config.toml   (제거하면 삭제)
  규칙      %APPDATA%\KakaoAntiAD\rules.toml    (직접 만든 경우만)
  로그      %LOCALAPPDATA%\KakaoAntiAD\logs\
  진단 덤프 %LOCALAPPDATA%\KakaoAntiAD\dumps\

설정·로그까지 모두 지우려면 ZIP의 install.ps1 을 -Uninstall -Purge 로 실행합니다:
  powershell -ExecutionPolicy Bypass -File install.ps1 -Uninstall -Purge
