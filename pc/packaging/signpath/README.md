# SignPath 코드 서명 설정 순서

릴리스 파일(실행 파일·MSI)에 [SignPath Foundation](https://signpath.org)의 무료 오픈소스 코드 서명을 받는 절차입니다.
서명이 설정되기 전에도 릴리스 워크플로는 동작하며, 그때는 서명 없이 릴리스합니다.

## 1. 신청 전 준비

1. 저장소를 공개(public)합니다. 라이선스(MIT)와 루트 README의 "코드 서명 정책" 절이 이미 들어 있습니다.
2. 첫 릴리스를 만듭니다. SignPath Foundation은 "이미 배포 중인 프로젝트"만 받습니다.
   ```powershell
   git tag v0.1.0
   git push origin v0.1.0     # .github/workflows/release.yml 이 서명 없는 릴리스를 만든다
   ```
3. GitHub와 SignPath 계정 모두 2단계 인증(MFA)을 켭니다 (필수 조건).

## 2. 신청

[signpath.org](https://signpath.org)의 신청 양식으로 오픈소스 프로젝트 등록을 신청합니다.
조건 원문: <https://signpath.org/terms.html>. 승인 여부는 SignPath가 판단합니다.

## 3. 승인 후 설정

1. SignPath 프로젝트의 Artifact Configuration에 [`artifact-configuration.xml`](artifact-configuration.xml)을 붙여넣습니다.
   저장할 때 SignPath 검증 오류가 나오면 그 안내에 맞춰 고칩니다.
2. 서명 정책(Signing Policy)을 만들고, 신뢰된 빌드 시스템으로 GitHub를 연결합니다.
3. GitHub 저장소 › Settings › Secrets and variables › Actions 에 다음을 넣습니다.

   | 종류 | 이름 | 값 |
   |---|---|---|
   | Secret | `SIGNPATH_API_TOKEN` | SignPath API 토큰 (서명 요청 권한) |
   | Variable | `SIGNPATH_ORGANIZATION_ID` | SignPath 조직 ID |
   | Variable | `SIGNPATH_PROJECT_SLUG` | SignPath 프로젝트 slug |
   | Variable | `SIGNPATH_SIGNING_POLICY_SLUG` | 서명 정책 slug |

4. 다음 버전 태그부터 워크플로가 서명 요청을 보냅니다. 릴리스마다 SignPath에서 직접 승인하면 서명된 파일로 릴리스가 만들어집니다.
5. 루트 README의 "현재 신청 전/심사 중" 문구를 지웁니다.

## 서명 흐름

```
GitHub Actions (windows-latest)
  build.ps1 ── exe, MSI(서명 전) ──▶ 업로드 ──▶ SignPath 서명 요청 ──(승인)──▶ 서명본 내려받기
                                                                              │
  finalize-signed.ps1 ◀───────────────────────────────────────────────────────┘
    서명 확인 → ZIP을 서명된 exe로 다시 묶음 → MSI 교체 → SHA256SUMS 다시 계산 → GitHub 릴리스
```

MSI는 안의 exe를 먼저 서명하고 MSI 자체를 다시 서명합니다(deep signing). 제품명(`KakaoAntiAD`)과 버전은 아티팩트 설정에서 강제합니다.
