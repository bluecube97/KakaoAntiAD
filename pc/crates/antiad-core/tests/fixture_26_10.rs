//! 실측 픽스처(카카오톡 PC 26.10.0.5364, `kakao-antiad --dump`로 저장) 회귀 테스트.
//! 카톡이 업데이트되면 새 버전 덤프를 fixtures/에 추가하고 같은 형식의 테스트를 만든다.

use std::collections::HashSet;

use antiad_core::detect::{Action, Health, LayoutGap, Options, RestoreHints, Target, detect, restore_plan};
use antiad_core::model::{DumpFile, ProcessSnapshot, Rect, WindowNode};
use antiad_core::rules::Rules;

const FIXTURE: &str = include_str!("../../../fixtures/kakaotalk-26.10.0.5364.json");

const MAIN: u64 = 0xa0a28;
const AD_POPUP: u64 = 0x71f46;
const ONLINE_MAIN_VIEW: u64 = 0x30a2c;
const LOCK_MODE_VIEW: u64 = 0x20aa0;

fn snapshot() -> ProcessSnapshot {
    let dump: DumpFile = serde_json::from_str(FIXTURE).expect("픽스처 JSON");
    assert_eq!(dump.processes.len(), 1);
    let snap = dump.processes.into_iter().next().unwrap();
    assert_eq!(snap.exe_version.as_deref(), Some("26.10.0.5364"));
    snap
}

fn opts() -> Options {
    Options { hide_promo: true }
}

fn none() -> HashSet<u64> {
    HashSet::new()
}

#[test]
fn recognizes_measured_structure() {
    let det = detect(&snapshot(), &Rules::builtin(), &opts(), &none());
    assert_eq!(det.health, Health::Ok);
    assert_eq!(det.main, Some(MAIN));
    assert_eq!(det.ad_popups, vec![AD_POPUP]);
    assert!(det.slot.is_some());
    assert_eq!(det.content_views.len(), 2);
    assert_eq!(det.layout_gap, Some(LayoutGap { px: 1, dpi: 96 }), "콘텐츠 하단 651, 광고 자리 상단 652");
}

#[test]
fn plans_hide_ad_and_expand_content() {
    let det = detect(&snapshot(), &Rules::builtin(), &opts(), &none());
    let slot = det.slot.unwrap();
    // 덤프 시점 카톡은 잠금 모드였다 (LockModeView 표시, OnlineMainView 숨김).
    // 메인 창 클라이언트 원점 (-539, 103), 콘텐츠 뷰 (-538, 104)-(-148, 651), 광고 자리 (-538, 652)-(-148, 752).
    let expand = |hwnd| Action::Resize { hwnd, target: Target::ContentView, width: 390, height: 648 };
    assert_eq!(
        det.plan,
        vec![
            Action::Hide { hwnd: AD_POPUP, target: Target::AdPopup },
            Action::Hide { hwnd: slot, target: Target::AdSlot },
            expand(ONLINE_MAIN_VIEW),
            expand(LOCK_MODE_VIEW),
        ]
    );
}

#[test]
fn hidden_chat_window_is_not_treated_as_main() {
    let snap = snapshot();
    let others: Vec<&WindowNode> =
        snap.windows.iter().filter(|w| w.owner == 0 && w.class == "EVA_Window_Dblclk" && w.hwnd != MAIN).collect();
    assert!(!others.is_empty(), "픽스처에 채팅방 창이 있어야 오탐 검사가 의미 있다");
    let det = detect(&snap, &Rules::builtin(), &opts(), &none());
    assert_eq!(det.main, Some(MAIN));
    assert!(det.plan.iter().all(|a| !others.iter().any(|o| a.hwnd() == o.hwnd)));
}

#[test]
fn promo_bubble_measured_shape_is_hidden() {
    // 덤프 시점엔 사라져 있던 말풍선을 실측 속성(156×44, WS_EX_LAYERED|WS_EX_TOOLWINDOW)으로 넣는다.
    let mut snap = snapshot();
    snap.windows.push(WindowNode {
        hwnd: 0x71f64,
        class: "EVA_Window_Dblclk".into(),
        title: String::new(),
        visible: true,
        style: 0x9400_0000,
        ex_style: 0x0008_0080,
        rect: Rect::new(-492, 513, -336, 557),
        client: Rect::new(-492, 513, -336, 557),
        owner: MAIN,
        dpi: 96,
        children: vec![],
    });
    let det = detect(&snap, &Rules::builtin(), &opts(), &none());
    assert!(det.plan.contains(&Action::Hide { hwnd: 0x71f64, target: Target::Promo }));
}

#[test]
fn applying_plan_converges() {
    let mut snap = snapshot();
    let rules = Rules::builtin();
    let plan = detect(&snap, &rules, &opts(), &none()).plan;
    apply_all(&mut snap, &plan);
    let after = detect(&snap, &rules, &opts(), &HashSet::from([AD_POPUP]));
    assert!(after.plan.is_empty(), "적용 후 다시 계산하면 할 일이 없어야 한다: {:?}", after.plan);
    assert_eq!(after.health, Health::Ok);
}

#[test]
fn restore_returns_to_measured_layout() {
    let original = snapshot();
    let mut snap = original.clone();
    let rules = Rules::builtin();
    let det = detect(&snap, &rules, &opts(), &none());
    apply_all(&mut snap, &det.plan);

    let hints = full_hints(&snapshot(), &rules);
    let plan = restore_plan(&snap, &rules, &hints);
    apply_all(&mut snap, &plan);
    assert_eq!(snap, original, "적용 → 되돌리기 후 실측 상태와 같아야 한다");
}

// ---- 교차 검증(Codex)에서 재현된 문제들의 회귀 테스트 ----

/// 이번 실행이 광고 팝업·광고 자리·두 콘텐츠 뷰를 모두 건드렸다는 기록.
fn full_hints(original: &ProcessSnapshot, rules: &Rules) -> RestoreHints {
    let det = detect(original, rules, &opts(), &none());
    RestoreHints {
        hidden_ads: HashSet::from([AD_POPUP]),
        hidden_slot: det.slot,
        touched_views: HashSet::from([ONLINE_MAIN_VIEW, LOCK_MODE_VIEW]),
        layout_gap: det.layout_gap,
    }
}

fn main_of(snap: &mut ProcessSnapshot) -> &mut WindowNode {
    snap.windows.iter_mut().find(|w| w.hwnd == MAIN).unwrap()
}

fn slot_of(snap: &ProcessSnapshot) -> WindowNode {
    let det = detect(snap, &Rules::builtin(), &opts(), &none());
    let main = snap.windows.iter().find(|w| w.hwnd == MAIN).unwrap();
    main.children.iter().find(|c| Some(c.hwnd) == det.slot).unwrap().clone()
}

#[test]
fn quit_before_queued_apply_is_processed_still_restores() {
    // 적용 요청(비동기)이 카톡에서 처리되기 전에 종료: 스냅샷은 원래 모양이지만, 큐에 남은 적용이 나중에 처리된다.
    let original = snapshot();
    let rules = Rules::builtin();
    let queued = detect(&original, &rules, &opts(), &none()).plan;
    let undo = restore_plan(&original, &rules, &full_hints(&original, &rules));
    assert!(!undo.is_empty(), "건드린 창은 원래 상태를 다시 지정해 큐 순서상 나중에 처리되게 한다");

    let mut snap = original.clone();
    apply_all(&mut snap, &queued); // 카톡이 나중에 처리한 적용
    apply_all(&mut snap, &undo); // 그 뒤에 처리된 되돌리기
    assert_eq!(snap, original);
}

#[test]
fn restore_during_resize_fixes_stale_hidden_view() {
    // 적용 후 창이 60px 커짐: 카톡은 광고 자리와 보이는 뷰를 옮겼지만 숨겨진 뷰는 예전 확장 높이(752)에 남았다.
    let rules = Rules::builtin();
    let original = snapshot();
    let hints = full_hints(&original, &rules);
    let mut snap = original.clone();
    let plan = detect(&snap, &rules, &opts(), &none()).plan;
    apply_all(&mut snap, &plan);
    let main = main_of(&mut snap);
    main.rect.bottom += 60;
    main.client.bottom += 60;
    let slot = main.children.iter_mut().find(|c| c.title.is_empty()).unwrap();
    slot.rect.top += 60;
    slot.rect.bottom += 60;
    main.children.iter_mut().find(|c| c.hwnd == LOCK_MODE_VIEW).unwrap().rect.bottom = 711;

    let undo = restore_plan(&snap, &rules, &hints);
    apply_all(&mut snap, &undo);
    let slot_top = slot_of(&snap).rect.top;
    let main = main_of(&mut snap);
    for view in [ONLINE_MAIN_VIEW, LOCK_MODE_VIEW] {
        let v = main.children.iter().find(|c| c.hwnd == view).unwrap();
        assert_eq!(v.rect.bottom, slot_top - 1, "뷰 {view:#x}는 광고 자리 위 1px 간격까지");
    }
}

#[test]
fn recycled_popup_handle_is_not_shown() {
    // 숨긴 광고 팝업의 핸들이 다른 대화상자에 재사용됨: 광고로 판별되지 않으면 보이지 않는다.
    let rules = Rules::builtin();
    let original = snapshot();
    let hints = full_hints(&original, &rules);
    let mut snap = original.clone();
    let popup = snap.windows.iter_mut().find(|w| w.hwnd == AD_POPUP).unwrap();
    popup.class = "OtherDialog".into();
    popup.title = "Private conversation".into();
    popup.children.clear();
    popup.visible = false;
    assert!(!restore_plan(&snap, &rules, &hints).iter().any(|a| a.hwnd() == AD_POPUP));
}

#[test]
fn ambiguous_slot_while_minimized_picks_the_real_one() {
    let rules = Rules::builtin();
    let original = snapshot();
    let mut snap = original.clone();
    let plan = detect(&snap, &rules, &opts(), &none()).plan;
    apply_all(&mut snap, &plan);
    let real_slot = slot_of(&snap).hwnd;
    let main = main_of(&mut snap);
    main.style |= 0x2000_0000;
    main.client = Rect::new(-32_000, -32_000, -32_000, -32_000);
    let mut decoy = main.children.iter().find(|c| c.hwnd == real_slot).unwrap().clone();
    decoy.hwnd = 0x1234f;
    decoy.rect.top -= 170;
    decoy.rect.bottom -= 170;
    main.children.insert(0, decoy);

    // 기록이 있으면 기록한 핸들, 없으면(이전 실행의 흔적) 가장 아래 후보.
    for hints in [full_hints(&original, &rules), RestoreHints::default()] {
        let undo = restore_plan(&snap, &rules, &hints);
        assert!(undo.contains(&Action::Show { hwnd: real_slot, target: Target::AdSlot }), "{undo:?}");
        assert!(!undo.iter().any(|a| a.hwnd() == 0x1234f));
        assert!(undo.iter().any(|a| a.hwnd() == ONLINE_MAIN_VIEW));
    }
}

#[test]
fn popup_hidden_without_main_is_restored_when_owner_visible() {
    let rules = Rules::builtin();
    let mut snap = snapshot();
    main_of(&mut snap).children.retain(|w| w.hwnd != ONLINE_MAIN_VIEW);
    let queued = detect(&snap, &rules, &opts(), &none()).plan;
    assert!(queued.contains(&Action::Hide { hwnd: AD_POPUP, target: Target::AdPopup }));
    apply_all(&mut snap, &queued);
    let hints = RestoreHints { hidden_ads: HashSet::from([AD_POPUP]), ..Default::default() };
    assert_eq!(restore_plan(&snap, &rules, &hints), vec![Action::Show { hwnd: AD_POPUP, target: Target::AdPopup }]);
}

#[test]
fn marker_must_match_exactly() {
    // "MOMENTUM ..." 같은 정상 WebView 창은 광고 자리와 떨어져 있으면 숨기지 않는다.
    let rules = Rules::builtin();
    let mut snap = snapshot();
    let p = snap.windows.iter_mut().find(|w| w.hwnd == AD_POPUP).unwrap();
    p.rect = Rect::new(-500, 150, -180, 550);
    fn retitle(n: &mut WindowNode) {
        if n.class == "Chrome_WidgetWin_1" {
            n.title = "MOMENTUM account settings".into();
        }
        n.children.iter_mut().for_each(retitle);
    }
    retitle(p);
    assert!(!detect(&snap, &rules, &opts(), &none()).plan.iter().any(|a| a.hwnd() == AD_POPUP));
}

#[test]
fn chat_room_title_like_marker_is_redacted() {
    let rules = Rules::builtin();
    let mut snap = snapshot();
    let i = snap.windows.iter().position(|w| w.title == "[redacted]" && w.owner == 0).unwrap();
    snap.windows[i].title = "MOMENT Private customer meeting".into();
    antiad_core::redact::redact(&mut snap, &rules);
    assert_eq!(snap.windows[i].title, "[redacted]");
}

fn apply_all(snap: &mut ProcessSnapshot, plan: &[Action]) {
    for action in plan {
        for top in &mut snap.windows {
            apply(top, action);
        }
    }
}

fn apply(node: &mut WindowNode, action: &Action) {
    match *action {
        Action::Hide { hwnd, .. } if node.hwnd == hwnd => node.visible = false,
        Action::Show { hwnd, .. } if node.hwnd == hwnd => node.visible = true,
        Action::Resize { hwnd, width, height, .. } if node.hwnd == hwnd => {
            node.rect = Rect::new(node.rect.left, node.rect.top, node.rect.left + width, node.rect.top + height);
        }
        _ => {}
    }
    for child in &mut node.children {
        apply(child, action);
    }
}
