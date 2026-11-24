//! KakaoAntiAD의 OS 무관 순수 로직.
//!
//! 창 트리 스냅샷([`model`])과 규칙([`rules`])을 받아 무엇을 숨기고 늘릴지([`detect`]) 계산하고,
//! 트레이에 보여줄 상태([`status`])를 판정한다. Win32 호출은 `kakao-antiad` 크레이트가 맡는다.
//! 이렇게 나눠 두면 실측 창 트리(JSON 픽스처)만으로 판별 로직을 테스트할 수 있다.

pub mod detect;
pub mod model;
pub mod redact;
pub mod rules;
pub mod status;
