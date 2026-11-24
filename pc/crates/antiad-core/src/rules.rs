//! 탐지 규칙. 기본값은 `pc/rules/default.toml`을 실행 파일에 내장한 것이다.

use std::fmt;

use serde::{Deserialize, Serialize};

/// 이 프로그램이 읽는 규칙 형식 버전. 형식이 바뀌면 올린다.
/// - 2: 프로모션 말풍선 `required_ex_style`(포함) → `ex_style`(정확히 일치)
/// - 3: 광고 표식 `marker_title_prefixes`(접두사) → `marker_titles`(정확히 일치)
pub const RULES_VERSION: u32 = 3;

/// 실행 파일에 내장되는 기본 규칙 원문.
pub const DEFAULT_RULES_TOML: &str = include_str!("../../../rules/default.toml");

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rules {
    pub version: u32,
    pub main: MainRule,
    pub content: ContentRule,
    pub slot: SlotRule,
    pub ad_popup: AdPopupRule,
    pub promo: PromoRule,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MainRule {
    /// 카카오톡 실행 파일 이름 (대소문자 무시).
    pub process: String,
    pub classes: Vec<String>,
    pub marker_child_prefixes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContentRule {
    pub title_prefixes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SlotRule {
    pub classes: Vec<String>,
    pub min_height: i32,
    pub max_height: i32,
    pub edge_tolerance: i32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AdPopupRule {
    pub classes: Vec<String>,
    pub marker_class: String,
    /// 광고 표식 창 제목 (정확히 일치해야 함).
    pub marker_titles: Vec<String>,
    pub webview_class: String,
    pub slot_tolerance: i32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PromoRule {
    pub classes: Vec<String>,
    /// 확장 스타일 (정확히 일치해야 함).
    pub ex_style: u32,
    pub max_width: i32,
    pub max_height: i32,
}

#[derive(Debug)]
pub enum RulesError {
    Syntax(toml::de::Error),
    /// 문법은 맞지만 쓸 수 없는 값 (빈 문자열처럼 모든 창에 맞아 버리는 값 등).
    Invalid(String),
}

impl fmt::Display for RulesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RulesError::Syntax(e) => write!(f, "규칙 문법 오류: {e}"),
            RulesError::Invalid(msg) => write!(f, "규칙 값 오류: {msg}"),
        }
    }
}

impl std::error::Error for RulesError {}

impl Rules {
    /// 내장 기본 규칙.
    pub fn builtin() -> Self {
        Self::parse(DEFAULT_RULES_TOML).expect("내장 기본 규칙은 항상 유효해야 한다")
    }

    /// 읽고 검증한다. 형식 버전 확인은 호출하는 쪽에서 한다(사용자에게 알릴 문구가 다르므로).
    pub fn parse(text: &str) -> Result<Self, RulesError> {
        let rules: Self = toml::from_str(text).map_err(RulesError::Syntax)?;
        rules.validate()?;
        Ok(rules)
    }

    /// 판별에 쓰는 목록에 빈 값이 있으면 모든 창에 맞아 버린다(예: 빈 접두사). 그런 규칙은 거부한다.
    fn validate(&self) -> Result<(), RulesError> {
        let lists: [(&str, &[String]); 8] = [
            ("main.classes", &self.main.classes),
            ("main.marker_child_prefixes", &self.main.marker_child_prefixes),
            ("content.title_prefixes", &self.content.title_prefixes),
            ("slot.classes", &self.slot.classes),
            ("ad_popup.classes", &self.ad_popup.classes),
            ("ad_popup.marker_titles", &self.ad_popup.marker_titles),
            ("promo.classes", &self.promo.classes),
            ("main.process", std::slice::from_ref(&self.main.process)),
        ];
        for (name, list) in lists {
            if list.is_empty() {
                return Err(RulesError::Invalid(format!("{name}: 비어 있음")));
            }
            if list.iter().any(|v| v.trim().is_empty()) {
                return Err(RulesError::Invalid(format!("{name}: 빈 문자열이 있음")));
            }
        }
        for (name, value) in [
            ("ad_popup.marker_class", &self.ad_popup.marker_class),
            ("ad_popup.webview_class", &self.ad_popup.webview_class),
        ] {
            if value.trim().is_empty() {
                return Err(RulesError::Invalid(format!("{name}: 빈 문자열")));
            }
        }
        if self.slot.min_height <= 0 || self.slot.min_height > self.slot.max_height {
            return Err(RulesError::Invalid("slot.min_height/max_height 범위가 잘못됨".into()));
        }
        if self.slot.edge_tolerance < 0 || self.ad_popup.slot_tolerance < 0 {
            return Err(RulesError::Invalid("허용 오차는 0 이상이어야 함".into()));
        }
        if self.promo.max_width <= 0 || self.promo.max_height <= 0 {
            return Err(RulesError::Invalid("promo.max_width/max_height는 0보다 커야 함".into()));
        }
        Ok(())
    }
}

pub(crate) fn has_prefix(text: &str, prefixes: &[String]) -> bool {
    prefixes.iter().any(|p| text.starts_with(p.as_str()))
}

pub(crate) fn is_one_of(text: &str, list: &[String]) -> bool {
    list.iter().any(|c| c == text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_rules_parse() {
        let rules = Rules::builtin();
        assert_eq!(rules.version, RULES_VERSION);
        assert_eq!(rules.main.process, "KakaoTalk.exe");
        assert_eq!(rules.promo.ex_style, 0x0008_0080);
        assert_eq!(rules.ad_popup.marker_titles, vec!["MOMENT 광고".to_string()]);
    }

    #[test]
    fn syntax_errors_are_rejected() {
        assert!(matches!(Rules::parse("version = 1"), Err(RulesError::Syntax(_))));
    }

    #[test]
    fn empty_matchers_are_rejected() {
        let empty_title = DEFAULT_RULES_TOML.replace(r#"marker_titles = ["MOMENT 광고"]"#, r#"marker_titles = [""]"#);
        assert_ne!(empty_title, DEFAULT_RULES_TOML);
        assert!(matches!(Rules::parse(&empty_title), Err(RulesError::Invalid(_))));

        let no_prefix = DEFAULT_RULES_TOML
            .replace(r#"title_prefixes = ["OnlineMainView_", "LockModeView_"]"#, r#"title_prefixes = []"#);
        assert_ne!(no_prefix, DEFAULT_RULES_TOML);
        assert!(matches!(Rules::parse(&no_prefix), Err(RulesError::Invalid(_))));
    }
}
