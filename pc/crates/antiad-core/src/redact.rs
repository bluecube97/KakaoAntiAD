//! 진단 덤프의 개인정보 제거.
//!
//! 카톡 창 제목에는 채팅방 이름(= 대화 상대 이름)이 들어갈 수 있다. 덤프는 저장소 픽스처나
//! 버그 리포트로 공유될 수 있으므로, 구조 판별에 필요한 제목만 남기고 나머지는 가린다.
//!
//! - 최상위 창: 메인 창과 OS·카톡 고정 제목만 남긴다. 채팅방 창 제목은 사용자가 정한 이름이므로
//!   어떤 모양이든(예: "MOMENT …", "Room_0x1f") 가린다.
//! - 하위 창: 고정 제목, 카톡 내부 뷰 이름(`OnlineMainView_0x…`), 광고 표식 창(표식 클래스 + 정확한 제목)만 남긴다.

use crate::model::{ProcessSnapshot, WindowNode};
use crate::rules::{Rules, is_one_of};

pub const REDACTED: &str = "[redacted]";

/// 카톡·OS가 붙이는 고정 제목들 (개인정보 아님).
const SAFE_TITLES: &[&str] = &[
    "Chrome Legacy Window",
    "_eva_Win32Timer_Window",
    "Default IME",
    "MSCTFIME UI",
    "GDI+ Window (KakaoTalk.exe)",
    "ActiveMovie Window",
];

pub fn redact(snap: &mut ProcessSnapshot, rules: &Rules) {
    let main = crate::detect::find_main(snap, rules).map(|m| m.hwnd);
    for top in &mut snap.windows {
        let keep = top.title.is_empty() || Some(top.hwnd) == main || SAFE_TITLES.contains(&top.title.as_str());
        if !keep {
            top.title = REDACTED.into();
        }
        for child in &mut top.children {
            redact_tree(child, rules);
        }
    }
}

fn redact_tree(node: &mut WindowNode, rules: &Rules) {
    if !is_safe_child(node, rules) {
        node.title = REDACTED.into();
    }
    for child in &mut node.children {
        redact_tree(child, rules);
    }
}

fn is_safe_child(node: &WindowNode, rules: &Rules) -> bool {
    let title = node.title.as_str();
    title.is_empty()
        || SAFE_TITLES.contains(&title)
        || is_view_id(title)
        || (node.class == rules.ad_popup.marker_class && is_one_of(title, &rules.ad_popup.marker_titles))
}

/// `OnlineMainView_0x00030a2c` 같은 카톡 내부 뷰 이름.
fn is_view_id(title: &str) -> bool {
    let Some((name, hex)) = title.rsplit_once("_0x") else {
        return false;
    };
    !name.is_empty()
        && name.chars().all(|c| c.is_ascii_alphanumeric())
        && !hex.is_empty()
        && hex.chars().all(|c| c.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(hwnd: u64, class: &str, title: &str, children: Vec<WindowNode>) -> WindowNode {
        WindowNode { hwnd, class: class.into(), title: title.into(), children, ..Default::default() }
    }

    fn eva(hwnd: u64, title: &str, children: Vec<WindowNode>) -> WindowNode {
        n(hwnd, "EVA_Window_Dblclk", title, children)
    }

    #[test]
    fn keeps_structure_titles_and_hides_names() {
        let rules = Rules::builtin();
        let mut snap = ProcessSnapshot {
            pid: 1,
            exe_version: None,
            windows: vec![
                eva(1, "카카오톡", vec![eva(2, "OnlineMainView_0x00030a2c", vec![])]),
                eva(3, "홍길동", vec![eva(4, "ChatRoomInputView_0x0001", vec![]), eva(5, "김철수", vec![])]),
                eva(
                    6,
                    "",
                    vec![
                        n(7, "Chrome_WidgetWin_1", "MOMENT 광고", vec![]),
                        n(8, "Chrome_RenderWidgetHostHWND", "Chrome Legacy Window", vec![]),
                    ],
                ),
                n(9, "IME", "Default IME", vec![]),
            ],
        };
        redact(&mut snap, &rules);
        let w = &snap.windows;
        assert_eq!(w[0].title, "카카오톡");
        assert_eq!(w[0].children[0].title, "OnlineMainView_0x00030a2c");
        assert_eq!(w[1].title, REDACTED);
        assert_eq!(w[1].children[0].title, "ChatRoomInputView_0x0001");
        assert_eq!(w[1].children[1].title, REDACTED);
        assert_eq!(w[2].children[0].title, "MOMENT 광고");
        assert_eq!(w[2].children[1].title, "Chrome Legacy Window");
        assert_eq!(w[3].title, "Default IME");
    }

    #[test]
    fn room_titles_that_look_structural_are_hidden() {
        // 채팅방 이름은 사용자가 정하므로, 광고 표식이나 뷰 이름처럼 생겨도 가린다.
        let rules = Rules::builtin();
        let mut snap = ProcessSnapshot {
            pid: 1,
            exe_version: None,
            windows: vec![
                eva(1, "MOMENT 광고", vec![]),
                eva(2, "MOMENT Private customer meeting", vec![]),
                eva(3, "Room_0x1f", vec![n(4, "EVA_ChildWindow", "MOMENT 광고", vec![])]),
            ],
        };
        redact(&mut snap, &rules);
        assert!(snap.windows.iter().all(|w| w.title == REDACTED));
        assert_eq!(snap.windows[2].children[0].title, REDACTED, "표식 클래스가 아닌 창의 표식 제목도 가림");
    }

    #[test]
    fn view_id_pattern() {
        assert!(is_view_id("LockModeView_0x00020aa0"));
        assert!(!is_view_id("홍길동_0x1"));
        assert!(!is_view_id("Room_0x"));
        assert!(!is_view_id("plain"));
    }
}
