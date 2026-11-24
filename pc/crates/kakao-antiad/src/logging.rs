//! 파일 로그: %LOCALAPPDATA%\KakaoAntiAD\logs\kakao-antiad.YYYY-MM-DD.log (최근 7개 유지).
//! 로그 수준은 환경 변수 `KAKAO_ANTIAD_LOG` (error|warn|info|debug|trace, 기본 info).

use tracing::level_filters::LevelFilter;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{Builder, Rotation};
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::fmt::time::FormatTime;

use crate::config;

/// 로그 시각을 현지 시각으로 찍는다.
struct LocalTime;

impl FormatTime for LocalTime {
    fn format_time(&self, w: &mut Writer<'_>) -> std::fmt::Result {
        write!(w, "{}", crate::win::local_timestamp_millis())
    }
}

/// 반환된 가드가 살아 있는 동안 로그가 기록된다.
pub fn init() -> Option<WorkerGuard> {
    let dir = config::logs_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let appender = Builder::new()
        .rotation(Rotation::DAILY)
        .filename_prefix("kakao-antiad")
        .filename_suffix("log")
        .max_log_files(7)
        .build(&dir)
        .ok()?;
    let (writer, guard) = tracing_appender::non_blocking(appender);
    let level =
        std::env::var("KAKAO_ANTIAD_LOG").ok().and_then(|v| v.parse::<LevelFilter>().ok()).unwrap_or(LevelFilter::INFO);
    tracing_subscriber::fmt().with_writer(writer).with_ansi(false).with_timer(LocalTime).with_max_level(level).init();

    // 패닉은 곧바로 프로세스 종료로 이어질 수 있어(Win32 콜백 안에서는 abort) 비동기 로그가 비워지지 않는다.
    // 그래서 panic.log에 동기로 직접 쓴다.
    let panic_log = dir.join("panic.log");
    std::panic::set_hook(Box::new(move |info| {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&panic_log) {
            let _ = writeln!(f, "{} 패닉: {info}", crate::win::local_timestamp_millis());
        }
        tracing::error!("패닉: {info}");
    }));
    Some(guard)
}
