//! KakaoAntiAD — 카카오톡 PC 광고 차단 (트레이 상주).
//!
//! 사용법:
//!   kakao-antiad.exe               트레이에 상주하며 광고를 숨긴다 (이미 실행 중이면 알림만)
//!   kakao-antiad.exe --autostart   Windows 시작 시 자동 실행용 (동작은 위와 같음)
//!   kakao-antiad.exe --dump [파일]  카톡 창 구조를 JSON으로 저장 (개인정보 제목은 가림)
//!   kakao-antiad.exe --quit        실행 중인 인스턴스를 종료 (카톡 화면 원상 복구)
//!   kakao-antiad.exe --cleanup     제거용: 종료 + 자동 실행 해제 + 설정 삭제 (설치 프로그램이 호출)

#![windows_subsystem = "windows"]

mod app;
mod autostart;
mod config;
mod diag;
mod logging;
mod tray;
mod win;

const USAGE: &str = "\
KakaoAntiAD - 카카오톡 PC 광고 차단

  kakao-antiad.exe               트레이에 상주하며 광고를 숨긴다
  kakao-antiad.exe --dump [파일]  카톡 창 구조를 JSON으로 저장
  kakao-antiad.exe --quit        실행 중인 인스턴스 종료
  kakao-antiad.exe --cleanup     제거용: 종료, 자동 실행 해제, 설정 삭제";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.first().map(String::as_str) {
        Some("--dump") => diag::run_cli(args.get(1).map(String::as_str)),
        Some("--quit") => app::request_quit(),
        Some("--cleanup") => app::cleanup(),
        Some("--help" | "-h") => {
            win::attach_console();
            println!("{USAGE}");
            0
        }
        _ => app::run(),
    };
    std::process::exit(code);
}
