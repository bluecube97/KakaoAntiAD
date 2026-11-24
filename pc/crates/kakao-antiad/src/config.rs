//! 사용자 설정(%APPDATA%\KakaoAntiAD\config.toml)과 규칙 덮어쓰기 파일.

use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

use antiad_core::rules::{RULES_VERSION, Rules};
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// 광고 차단 켜기.
    pub enabled: bool,
    /// 프로모션 말풍선 숨기기.
    pub hide_promo: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self { enabled: true, hide_promo: true }
    }
}

fn env_dir(var: &str) -> PathBuf {
    std::env::var_os(var).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(".")).join("KakaoAntiAD")
}

/// 설정·규칙 (로밍).
pub fn roaming_dir() -> PathBuf {
    env_dir("APPDATA")
}

/// 로그·덤프 (로컬).
pub fn local_dir() -> PathBuf {
    env_dir("LOCALAPPDATA")
}

pub fn logs_dir() -> PathBuf {
    local_dir().join("logs")
}

/// 메모장 등이 붙이는 UTF-8 BOM을 뗀다 (TOML 파서는 BOM을 받지 않는다).
fn strip_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

fn config_path() -> PathBuf {
    roaming_dir().join("config.toml")
}

/// 설정 파일을 지운다 (제거 시: 다시 설치하면 처음 설치처럼 동작하도록). 없으면 성공으로 본다.
pub fn remove() -> std::io::Result<()> {
    match fs::remove_file(config_path()) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

pub fn rules_override_path() -> PathBuf {
    roaming_dir().join("rules.toml")
}

/// (설정, 첫 실행 여부).
pub fn load() -> (Config, bool) {
    match fs::read_to_string(config_path()) {
        Ok(text) => {
            let config = toml::from_str(strip_bom(&text)).unwrap_or_else(|e| {
                warn!(error = %e, "설정 파일 오류 — 기본값 사용");
                Config::default()
            });
            (config, false)
        }
        Err(e) if e.kind() == ErrorKind::NotFound => (Config::default(), true),
        Err(e) => {
            warn!(error = %e, "설정 파일을 읽지 못함 — 기본값 사용");
            (Config::default(), false)
        }
    }
}

/// 저장에 성공하면 true.
pub fn save(config: &Config) -> bool {
    let path = config_path();
    let result = fs::create_dir_all(roaming_dir())
        .and_then(|()| fs::write(&path, toml::to_string_pretty(config).unwrap_or_default()));
    match result {
        Ok(()) => true,
        Err(e) => {
            warn!(error = %e, path = %path.display(), "설정 저장 실패");
            false
        }
    }
}

/// 사용자 규칙 파일이 있으면 그것을, 없거나 잘못됐으면 내장 규칙을 쓴다.
pub fn load_rules() -> Rules {
    let path = rules_override_path();
    match fs::read_to_string(&path) {
        Ok(text) => match Rules::parse(strip_bom(&text)) {
            Ok(rules) if rules.version != RULES_VERSION => {
                warn!(
                    path = %path.display(),
                    found = rules.version,
                    expected = RULES_VERSION,
                    "사용자 규칙의 형식 버전이 다름 — 내장 규칙 사용 (rules/default.toml 형식으로 다시 작성 필요)"
                );
                Rules::builtin()
            }
            Ok(rules) => {
                info!(path = %path.display(), "사용자 규칙 사용");
                rules
            }
            Err(e) => {
                warn!(error = %e, path = %path.display(), "사용자 규칙 오류 — 내장 규칙 사용");
                Rules::builtin()
            }
        },
        Err(_) => Rules::builtin(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_use_defaults() {
        let c: Config = toml::from_str("enabled = false").unwrap();
        assert_eq!(c, Config { enabled: false, hide_promo: true });
    }

    #[test]
    fn bom_is_ignored() {
        let with_bom = format!("\u{feff}{}", antiad_core::rules::DEFAULT_RULES_TOML);
        assert!(Rules::parse(strip_bom(&with_bom)).is_ok());
        assert!(!toml::from_str::<Config>(strip_bom("\u{feff}enabled = false")).unwrap().enabled);
    }

    #[test]
    fn round_trip() {
        let c = Config { enabled: true, hide_promo: false };
        let back: Config = toml::from_str(&toml::to_string_pretty(&c).unwrap()).unwrap();
        assert_eq!(back, c);
    }
}
