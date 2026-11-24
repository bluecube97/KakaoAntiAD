//! 진단 덤프: 카톡 창 구조를 JSON으로 저장한다 (업데이트 대응·테스트 픽스처용).
//! 채팅방 이름 등 개인정보가 들어갈 수 있는 창 제목은 가린다.

use std::collections::HashMap;
use std::io;
use std::path::PathBuf;

use antiad_core::model::DumpFile;
use antiad_core::redact::redact;
use antiad_core::rules::Rules;

use crate::config;
use crate::win::{self, snapshot};

pub fn capture_all(rules: &Rules) -> DumpFile {
    let mut cache = HashMap::new();
    let processes = snapshot::find_kakao_pids(&rules.main, &mut cache)
        .into_iter()
        .map(|pid| {
            let mut snap = snapshot::capture(pid);
            snap.exe_version = snapshot::process_exe_path(pid).and_then(|p| snapshot::file_version(&p));
            redact(&mut snap, rules);
            snap
        })
        .collect();
    DumpFile { tool_version: env!("CARGO_PKG_VERSION").into(), captured_at: win::local_timestamp(), processes }
}

/// 덤프를 저장하고 경로를 돌려준다. 경로를 안 주면 %LOCALAPPDATA%\KakaoAntiAD\dumps\ 아래.
pub fn dump(rules: &Rules, path: Option<PathBuf>) -> io::Result<PathBuf> {
    let file = capture_all(rules);
    let path = path.unwrap_or_else(|| {
        let version =
            file.processes.first().and_then(|p| p.exe_version.clone()).unwrap_or_else(|| "not-running".into());
        config::local_dir().join("dumps").join(format!("kakaotalk-{version}-{}.json", win::compact_timestamp()))
    });
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, serde_json::to_string_pretty(&file).map_err(io::Error::other)?)?;
    Ok(path)
}

/// `--dump [파일]` 명령줄 모드.
pub fn run_cli(path: Option<&str>) -> i32 {
    win::attach_console();
    let rules = config::load_rules();
    match dump(&rules, path.map(PathBuf::from)) {
        Ok(p) => {
            println!("{}", p.display());
            0
        }
        Err(e) => {
            eprintln!("덤프 실패: {e}");
            1
        }
    }
}
