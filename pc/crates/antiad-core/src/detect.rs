//! 스냅샷과 규칙으로 광고 관련 창을 찾아, 적용할 동작 목록(Plan)을 계산한다.
//!
//! 계획은 **현재 상태와 목표 상태의 차이**만 담는다. 이미 숨겨져 있거나 이미 늘어난 창은
//! 계획에 들어가지 않으므로, 같은 스냅샷에 반복 적용해도 아무 일도 일어나지 않는다(멱등).
//!
//! 되돌리기([`restore_plan`])도 기록이 아니라 **되돌릴 때의 창 구조**로 계산한다. 그래서 이전 실행이
//! 비정상 종료하며 남긴 상태나, 그 사이 창 크기가 바뀐 경우에도 올바르게 복구된다.

use std::collections::HashSet;

use crate::model::{ProcessSnapshot, WindowNode};
use crate::rules::{Rules, has_prefix, is_one_of};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// 프로모션 말풍선도 숨길지.
    pub hide_promo: bool,
}

/// 동작 대상의 종류.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Target {
    AdPopup,
    AdSlot,
    ContentView,
    Promo,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Hide {
        hwnd: u64,
        target: Target,
    },
    /// 활성화하지 않고 다시 보이게 한다 (되돌리기용).
    Show {
        hwnd: u64,
        target: Target,
    },
    /// 위치는 그대로 두고 크기만 바꾼다. 부모 좌표가 필요 없어서 메인 창이 최소화된 상태에서도 쓸 수 있다.
    Resize {
        hwnd: u64,
        target: Target,
        width: i32,
        height: i32,
    },
}

impl Action {
    pub fn hwnd(&self) -> u64 {
        match *self {
            Action::Hide { hwnd, .. } | Action::Show { hwnd, .. } | Action::Resize { hwnd, .. } => hwnd,
        }
    }
}

/// 카톡 원래 레이아웃에서 관찰한 콘텐츠 하단~광고 자리 상단 간격과, 관찰 당시 DPI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayoutGap {
    pub px: i32,
    pub dpi: u32,
}

impl LayoutGap {
    /// 다른 DPI에서의 간격 (배율이 바뀐 경우 환산, 같으면 그대로).
    pub fn at_dpi(&self, dpi: u32) -> i32 {
        if dpi == self.dpi || dpi == 0 || self.dpi == 0 {
            self.px
        } else {
            (f64::from(self.px) * f64::from(dpi) / f64::from(self.dpi)).round() as i32
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Health {
    /// 카카오톡 프로세스는 있지만 메인 화면이 아직 없다 (로그인 화면, 시작 중 등).
    NoMainWindow,
    /// 구조를 정상적으로 인식했다.
    Ok,
    /// 광고가 나왔는데 처리에 필요한 구조를 찾지 못했다 → 업데이트로 구조가 바뀌었을 가능성.
    StructureChanged(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Detection {
    pub main: Option<u64>,
    pub slot: Option<u64>,
    pub content_views: Vec<u64>,
    pub ad_popups: Vec<u64>,
    pub promos: Vec<u64>,
    /// 카톡 원래 레이아웃에서 관찰한 콘텐츠 하단~광고 자리 상단 간격 (복구에 쓴다).
    pub layout_gap: Option<LayoutGap>,
    pub health: Health,
    pub plan: Vec<Action>,
}

impl Detection {
    fn empty(main: Option<u64>, health: Health) -> Self {
        Self {
            main,
            slot: None,
            content_views: Vec::new(),
            ad_popups: Vec::new(),
            promos: Vec::new(),
            layout_gap: None,
            health,
            plan: Vec::new(),
        }
    }
}

/// 카톡 원래 레이아웃의 콘텐츠 하단~광고 자리 상단 간격 기본값 (26.10 실측: 1px 구분선, 96 DPI 기준).
/// 실행 중에 원래 레이아웃을 관찰하면 그 값([`Detection::layout_gap`])을 대신 쓴다.
pub const DEFAULT_LAYOUT_GAP: i32 = 1;

fn scale_fn(main: &WindowNode) -> impl Fn(i32) -> i32 {
    let scale = if main.dpi == 0 { 1.0 } else { f64::from(main.dpi) / 96.0 };
    move |v: i32| (f64::from(v) * scale).round() as i32
}

/// `hidden_ads`: 이번 실행에서 우리가 숨긴 광고 팝업. 숨긴 뒤에도 "광고가 나온 적 있음"을 알기 위해 쓴다.
pub fn detect(snap: &ProcessSnapshot, rules: &Rules, opts: &Options, hidden_ads: &HashSet<u64>) -> Detection {
    let Some(main) = find_main(snap, rules) else {
        return detect_without_main(snap, rules, hidden_ads);
    };

    // 최소화 상태에서는 좌표가 의미 없다. 복원되면 이벤트가 와서 다시 계산한다.
    if main.is_minimized() || main.client.is_empty() {
        return Detection::empty(Some(main.hwnd), Health::Ok);
    }

    let mut det = Detection::empty(Some(main.hwnd), Health::Ok);
    let px = scale_fn(main);

    let content = content_views(main, rules);
    det.content_views = content.iter().map(|c| c.hwnd).collect();

    let slot = find_slot(main, rules, &px);
    det.slot = slot.map(|s| s.hwnd);

    let owned: Vec<&WindowNode> = snap.windows.iter().filter(|w| w.owner == main.hwnd).collect();

    let ad_popups: Vec<&WindowNode> = owned
        .iter()
        .copied()
        .filter(|w| is_strong_ad_popup(w, rules) || slot.is_some_and(|s| is_weak_ad_popup(w, s, rules, &px)))
        .collect();
    det.ad_popups = ad_popups.iter().map(|w| w.hwnd).collect();

    for popup in &ad_popups {
        if popup.visible {
            det.plan.push(Action::Hide { hwnd: popup.hwnd, target: Target::AdPopup });
        }
    }

    if let Some(slot) = slot {
        if slot.visible {
            det.layout_gap = content
                .iter()
                .filter(|v| v.rect.bottom <= slot.rect.top)
                .map(|v| slot.rect.top - v.rect.bottom)
                .min()
                .map(|px| LayoutGap { px, dpi: main.dpi });
            det.plan.push(Action::Hide { hwnd: slot.hwnd, target: Target::AdSlot });
        }
        // 광고 자리를 숨긴 만큼 콘텐츠 영역을 광고 자리의 하단까지 늘린다.
        // (클라이언트 하단이 아니라 슬롯 하단: 카톡이 그리는 1px 테두리를 덮지 않기 위해)
        let bottom = slot.rect.bottom;
        for view in &content {
            if view.rect.bottom != bottom && view.rect.top < bottom {
                det.plan.push(Action::Resize {
                    hwnd: view.hwnd,
                    target: Target::ContentView,
                    width: view.rect.width(),
                    height: bottom - view.rect.top,
                });
            }
        }
    }

    if opts.hide_promo {
        for w in owned.iter().copied() {
            if is_promo(w, main, rules, &px) && !det.ad_popups.contains(&w.hwnd) {
                det.promos.push(w.hwnd);
                if w.visible {
                    det.plan.push(Action::Hide { hwnd: w.hwnd, target: Target::Promo });
                }
            }
        }
    }

    // 광고가 "나온 적 있는지"는 지금 보이는지 + 우리가 숨겼는지로 판단한다.
    // (숨긴 뒤에는 안 보이므로 가시성만 보면 경고가 곧바로 사라져 버린다)
    let ad_shown = ad_popups.iter().any(|p| p.visible || hidden_ads.contains(&p.hwnd));
    det.health = if content.is_empty() {
        Health::StructureChanged("콘텐츠 영역을 찾지 못함".into())
    } else if slot.is_none() && ad_shown {
        Health::StructureChanged("광고는 나오지만 광고 자리를 찾지 못함".into())
    } else {
        Health::Ok
    };
    det
}

/// 메인 창을 못 찾은 경우: 강한 판별로 확실한 광고 팝업만 숨긴다.
fn detect_without_main(snap: &ProcessSnapshot, rules: &Rules, hidden_ads: &HashSet<u64>) -> Detection {
    let mut det = Detection::empty(None, Health::NoMainWindow);
    for popup in snap.windows.iter().filter(|w| w.owner != 0 && is_strong_ad_popup(w, rules)) {
        det.ad_popups.push(popup.hwnd);
        if popup.visible {
            det.plan.push(Action::Hide { hwnd: popup.hwnd, target: Target::AdPopup });
        }
        if popup.visible || hidden_ads.contains(&popup.hwnd) {
            det.health = Health::StructureChanged("광고는 나오지만 메인 창을 인식하지 못함".into());
        }
    }
    det
}

/// 되돌릴 때 참고할 이번 실행의 기록.
#[derive(Clone, Debug, Default)]
pub struct RestoreHints {
    /// 우리가 숨긴 광고 팝업.
    pub hidden_ads: HashSet<u64>,
    /// 우리가 숨긴 광고 자리.
    pub hidden_slot: Option<u64>,
    /// 우리가 크기를 바꾼 콘텐츠 뷰.
    pub touched_views: HashSet<u64>,
    /// 관찰한 원래 레이아웃 간격 (없으면 기본값을 DPI로 환산).
    pub layout_gap: Option<LayoutGap>,
}

/// 현재 창 구조를 보고 원래 상태로 되돌리는 동작을 계산한다.
///
/// 두 가지를 함께 본다.
/// 1. **모양**: 광고 자리가 숨겨져 있고 콘텐츠가 우리가 늘린 모양(하단 = 광고 자리 하단)이면 되돌린다.
///    기록이 없는 이전 실행의 흔적도 이것으로 알아본다.
/// 2. **기록(hints)**: 이번 실행이 건드린 창은 지금 모양과 상관없이 원래 상태로 한 번 더 정한다(보정 동작).
///    우리가 보낸 비동기 숨김·확장이 카톡에서 아직 처리되지 않았을 수 있고(되돌리기가 그보다 먼저 보이면
///    나중에 처리된 적용이 이긴다), 창 크기가 바뀌는 중이라 늘린 높이가 어긋나 있을 수도 있기 때문이다.
///    이미 원래 상태인 창에 같은 상태를 다시 지정하는 것은 아무 영향이 없다.
///
/// - 광고 자리: 다시 보인다. 최소화 중에는 클라이언트 영역이 비므로 기록한 핸들을 먼저 쓰고,
///   없으면 자식 창끼리의 상대 위치로 찾는다.
/// - 콘텐츠 뷰: `광고 자리 상단 - 간격` 높이로 정한다 (위치는 그대로, 크기만).
/// - 광고 팝업: 이번 실행이 숨긴 것 중 **지금도 광고로 판별되는 것만**(핸들이 다른 창에 재사용됐을 수 있음),
///   소유 창이 보이고 최소화되지 않았을 때만 다시 보인다. 소유 창이 숨겨진 상태에서 보이면 광고 창만
///   바탕화면에 떠 있게 된다. 이때는 카톡이 다음 광고 교체 때 다시 띄운다.
///
/// 기록 없이(빈 hints) 부르면 모양만 보므로, 아무것도 바뀌어 있지 않으면 빈 계획이다 (반복 호출해도 안전).
pub fn restore_plan(snap: &ProcessSnapshot, rules: &Rules, hints: &RestoreHints) -> Vec<Action> {
    let mut plan = Vec::new();
    let Some(main) = find_main(snap, rules) else {
        restore_popups_without_main(snap, rules, hints, &mut plan);
        return plan;
    };
    let px = scale_fn(main);
    let usable = !main.is_minimized() && !main.client.is_empty();
    let content = content_views(main, rules);
    let known_slot =
        hints.hidden_slot.and_then(|h| main.children.iter().find(|c| c.hwnd == h && is_slot_shaped(c, rules, &px)));
    let slot = known_slot
        .or_else(|| if usable { find_slot(main, rules, &px) } else { find_slot_relative(main, &content, rules, &px) });

    if let Some(slot) = slot {
        let is_expanded = |v: &WindowNode| v.rect.bottom == slot.rect.bottom && v.rect.top < slot.rect.top;
        let any_expanded = content.iter().any(|v| is_expanded(v));
        let ours = hints.hidden_slot == Some(slot.hwnd);
        if ours || (!slot.visible && any_expanded) {
            plan.push(Action::Show { hwnd: slot.hwnd, target: Target::AdSlot });
        }
        let gap = hints.layout_gap.map_or_else(|| px(DEFAULT_LAYOUT_GAP), |g| g.at_dpi(main.dpi));
        let original_bottom = slot.rect.top - gap;
        for view in &content {
            let touched = hints.touched_views.contains(&view.hwnd);
            if (touched || is_expanded(view)) && view.rect.top < original_bottom {
                plan.push(Action::Resize {
                    hwnd: view.hwnd,
                    target: Target::ContentView,
                    width: view.rect.width(),
                    height: original_bottom - view.rect.top,
                });
            }
        }
    }

    if usable && main.visible && !hints.hidden_ads.is_empty() {
        for popup in snap.windows.iter().filter(|w| w.owner == main.hwnd && hints.hidden_ads.contains(&w.hwnd)) {
            if is_strong_ad_popup(popup, rules) || slot.is_some_and(|s| is_weak_ad_popup(popup, s, rules, &px)) {
                plan.push(Action::Show { hwnd: popup.hwnd, target: Target::AdPopup });
            }
        }
    }
    plan
}

/// 메인 화면을 인식하지 못할 때 숨긴 광고(강한 판별로만 숨김): 소유 창이 보이면 다시 보인다.
fn restore_popups_without_main(snap: &ProcessSnapshot, rules: &Rules, hints: &RestoreHints, plan: &mut Vec<Action>) {
    for popup in snap.windows.iter().filter(|w| w.owner != 0 && hints.hidden_ads.contains(&w.hwnd)) {
        let owner_shown = snap
            .windows
            .iter()
            .find(|o| o.hwnd == popup.owner)
            .is_some_and(|o| o.visible && !o.is_minimized() && !o.client.is_empty());
        if owner_shown && is_strong_ad_popup(popup, rules) {
            plan.push(Action::Show { hwnd: popup.hwnd, target: Target::AdPopup });
        }
    }
}

pub fn find_main<'a>(snap: &'a ProcessSnapshot, rules: &Rules) -> Option<&'a WindowNode> {
    snap.windows.iter().find(|w| {
        w.owner == 0
            && is_one_of(&w.class, &rules.main.classes)
            && w.children.iter().any(|c| has_prefix(&c.title, &rules.main.marker_child_prefixes))
    })
}

fn content_views<'a>(main: &'a WindowNode, rules: &Rules) -> Vec<&'a WindowNode> {
    main.children.iter().filter(|c| has_prefix(&c.title, &rules.content.title_prefixes)).collect()
}

fn find_slot<'a>(main: &'a WindowNode, rules: &Rules, px: &dyn Fn(i32) -> i32) -> Option<&'a WindowNode> {
    let tol = px(rules.slot.edge_tolerance);
    let (min_h, max_h) = (px(rules.slot.min_height), px(rules.slot.max_height));
    main.children.iter().find(|c| {
        is_one_of(&c.class, &rules.slot.classes)
            && c.title.is_empty()
            && (c.rect.bottom - main.client.bottom).abs() <= tol
            && (c.rect.left - main.client.left).abs() <= tol
            && (c.rect.right - main.client.right).abs() <= tol
            && (min_h..=max_h).contains(&c.rect.height())
    })
}

/// 광고 자리처럼 생긴 창인지 (클래스, 제목 없음, 높이 범위). 위치는 보지 않는다.
fn is_slot_shaped(c: &WindowNode, rules: &Rules, px: &dyn Fn(i32) -> i32) -> bool {
    is_one_of(&c.class, &rules.slot.classes)
        && c.title.is_empty()
        && (px(rules.slot.min_height)..=px(rules.slot.max_height)).contains(&c.rect.height())
}

/// 메인 창이 최소화돼 클라이언트 기준을 쓸 수 없을 때: 콘텐츠 뷰와 좌우가 맞고 그보다 아래에 있는 후보 중
/// **가장 아래** 것 (광고 자리는 메인 창 맨 아래에 있다).
fn find_slot_relative<'a>(
    main: &'a WindowNode,
    content: &[&WindowNode],
    rules: &Rules,
    px: &dyn Fn(i32) -> i32,
) -> Option<&'a WindowNode> {
    let tol = px(rules.slot.edge_tolerance);
    main.children
        .iter()
        .filter(|c| {
            is_slot_shaped(c, rules, px)
                && content.iter().any(|v| {
                    (c.rect.left - v.rect.left).abs() <= tol
                        && (c.rect.right - v.rect.right).abs() <= tol
                        && c.rect.top > v.rect.top
                })
        })
        .max_by_key(|c| c.rect.bottom)
}

/// 하위에 "MOMENT 광고" 표식 창(표식 클래스 + 정확한 제목)이 있는 팝업.
fn is_strong_ad_popup(w: &WindowNode, rules: &Rules) -> bool {
    let r = &rules.ad_popup;
    is_one_of(&w.class, &r.classes)
        && w.descendants().iter().any(|d| d.class == r.marker_class && is_one_of(&d.title, &r.marker_titles))
}

/// 표식은 없지만 WebView2를 품고 있고 광고 자리와 정확히 겹치는 팝업.
fn is_weak_ad_popup(w: &WindowNode, slot: &WindowNode, rules: &Rules, px: &dyn Fn(i32) -> i32) -> bool {
    let r = &rules.ad_popup;
    is_one_of(&w.class, &r.classes)
        && w.rect.approx_eq(&slot.rect, px(r.slot_tolerance))
        && w.descendants().iter().any(|d| d.class == r.webview_class)
}

/// 확장 스타일은 실측값과 **정확히 같아야** 한다. 카톡 자체의 작은 메뉴·알림을 숨기는 오탐을 막기 위해서다.
fn is_promo(w: &WindowNode, main: &WindowNode, rules: &Rules, px: &dyn Fn(i32) -> i32) -> bool {
    let r = &rules.promo;
    is_one_of(&w.class, &r.classes)
        && w.children.is_empty()
        && w.ex_style == r.ex_style
        && !w.rect.is_empty()
        && w.rect.width() <= px(r.max_width)
        && w.rect.height() <= px(r.max_height)
        && main.rect.contains(&w.rect)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Rect;

    fn node(hwnd: u64, class: &str, title: &str, rect: Rect) -> WindowNode {
        WindowNode {
            hwnd,
            class: class.into(),
            title: title.into(),
            visible: true,
            rect,
            client: rect,
            dpi: 96,
            ..Default::default()
        }
    }

    /// 26.10.0.5364 실측 구조를 단순화한 합성 스냅샷 (좌표는 실측값).
    fn kakao_26_10() -> ProcessSnapshot {
        let mut main = node(1, "EVA_Window_Dblclk", "카카오톡", Rect::new(-539, 103, -147, 753));
        main.client = Rect::new(-538, 104, -148, 752);
        main.children = vec![
            node(2, "EVA_ChildWindow", "OnlineMainView_0x00030a2c", Rect::new(-538, 134, -148, 651)),
            WindowNode {
                visible: false,
                ..node(3, "EVA_ChildWindow_Dblclk", "LockModeView_0x00020aa0", Rect::new(-538, 134, -148, 651))
            },
            node(4, "EVA_ChildWindow", "", Rect::new(-538, 652, -148, 752)),
        ];

        let ad_rect = Rect::new(-538, 652, -148, 752);
        let mut ad = node(10, "EVA_Window_Dblclk", "", ad_rect);
        ad.owner = 1;
        ad.children = vec![WindowNode {
            children: vec![WindowNode {
                children: vec![node(13, "Chrome_RenderWidgetHostHWND", "Chrome Legacy Window", ad_rect)],
                ..node(12, "Chrome_WidgetWin_1", "MOMENT 광고", ad_rect)
            }],
            ..node(11, "Chrome_WidgetWin_0", "", ad_rect)
        }];

        let mut promo = node(20, "EVA_Window_Dblclk", "", Rect::new(-492, 513, -336, 557));
        promo.owner = 1;
        promo.ex_style = 0x0008_0080;

        ProcessSnapshot { pid: 100, exe_version: None, windows: vec![main, ad, promo] }
    }

    fn opts() -> Options {
        Options { hide_promo: true }
    }

    fn none() -> HashSet<u64> {
        HashSet::new()
    }

    fn expand(hwnd: u64) -> Action {
        Action::Resize { hwnd, target: Target::ContentView, width: 390, height: 618 }
    }

    fn shrink(hwnd: u64, height: i32) -> Action {
        Action::Resize { hwnd, target: Target::ContentView, width: 390, height }
    }

    #[test]
    fn plans_hide_and_expand_on_measured_structure() {
        let det = detect(&kakao_26_10(), &Rules::builtin(), &opts(), &none());
        assert_eq!(det.health, Health::Ok);
        assert_eq!(det.main, Some(1));
        assert_eq!(det.slot, Some(4));
        assert_eq!(det.layout_gap, Some(LayoutGap { px: 1, dpi: 96 }));
        assert_eq!(
            det.plan,
            vec![
                Action::Hide { hwnd: 10, target: Target::AdPopup },
                Action::Hide { hwnd: 4, target: Target::AdSlot },
                expand(2),
                expand(3),
                Action::Hide { hwnd: 20, target: Target::Promo },
            ]
        );
    }

    #[test]
    fn already_applied_state_yields_empty_plan() {
        let mut snap = kakao_26_10();
        let rules = Rules::builtin();
        for action in detect(&snap, &rules, &opts(), &none()).plan {
            apply_to_snapshot(&mut snap, &action);
        }
        let det = detect(&snap, &rules, &opts(), &HashSet::from([10]));
        assert!(det.plan.is_empty(), "멱등이어야 함: {:?}", det.plan);
        assert_eq!(det.health, Health::Ok);
    }

    #[test]
    fn over_expanded_view_is_corrected() {
        // 이전 버전이 남긴 상태: 콘텐츠가 광고 자리보다 더 아래(753)까지 늘어나 있음.
        let mut snap = kakao_26_10();
        snap.windows[0].children[0].rect.bottom = 753;
        let det = detect(&snap, &Rules::builtin(), &opts(), &none());
        assert!(det.plan.contains(&expand(2)));
    }

    #[test]
    fn promo_is_kept_when_option_off() {
        let det = detect(&kakao_26_10(), &Rules::builtin(), &Options { hide_promo: false }, &none());
        assert!(!det.plan.iter().any(|a| matches!(a, Action::Hide { target: Target::Promo, .. })));
    }

    #[test]
    fn promo_requires_exact_ex_style() {
        // 같은 크기라도 확장 스타일이 다르면(예: 카톡 자체 알림에 TOPMOST가 붙은 경우) 건드리지 않는다.
        let mut snap = kakao_26_10();
        snap.windows[2].ex_style = 0x0008_0088;
        let det = detect(&snap, &Rules::builtin(), &opts(), &none());
        assert!(det.promos.is_empty());
    }

    #[test]
    fn non_ad_webview_popup_is_not_hidden() {
        // 카톡 내 ChatGPT 같은 정상 WebView2 팝업: 표식 없음, 광고 자리와 위치 다름.
        let mut snap = kakao_26_10();
        let rect = Rect::new(-500, 200, -200, 600);
        let mut chat = node(30, "EVA_Window_Dblclk", "", rect);
        chat.owner = 1;
        chat.children = vec![WindowNode {
            children: vec![node(32, "Chrome_RenderWidgetHostHWND", "Chrome Legacy Window", rect)],
            ..node(31, "Chrome_WidgetWin_1", "ChatGPT", rect)
        }];
        snap.windows.push(chat);
        let det = detect(&snap, &Rules::builtin(), &opts(), &none());
        assert!(!det.ad_popups.contains(&30));
        assert!(!det.plan.iter().any(|a| a.hwnd() == 30));
    }

    #[test]
    fn unmarked_webview_on_slot_is_hidden() {
        // 광고 제목 표식이 바뀌어도, 광고 자리에 정확히 겹치는 WebView2 팝업이면 광고로 본다.
        let mut snap = kakao_26_10();
        snap.windows[1].children[0].children[0].title = "AD".into();
        let det = detect(&snap, &Rules::builtin(), &opts(), &none());
        assert!(det.plan.contains(&Action::Hide { hwnd: 10, target: Target::AdPopup }));
    }

    #[test]
    fn login_screen_is_not_main() {
        let mut snap = kakao_26_10();
        snap.windows[0].children.retain(|c| !c.title.starts_with("OnlineMainView_"));
        snap.windows[1].visible = false;
        let det = detect(&snap, &Rules::builtin(), &opts(), &none());
        assert_eq!(det.main, None);
        assert_eq!(det.health, Health::NoMainWindow);
        assert!(det.plan.is_empty());
    }

    #[test]
    fn unrecognized_main_warning_survives_hiding() {
        let mut snap = kakao_26_10();
        snap.windows[0].children.retain(|c| !c.title.starts_with("OnlineMainView_"));
        let det = detect(&snap, &Rules::builtin(), &opts(), &none());
        assert!(matches!(det.health, Health::StructureChanged(_)));
        assert_eq!(det.plan, vec![Action::Hide { hwnd: 10, target: Target::AdPopup }]);

        // 숨긴 뒤 다시 판별해도 경고가 유지되어야 트레이가 "확인 필요"로 바뀐다.
        snap.windows[1].visible = false;
        let det = detect(&snap, &Rules::builtin(), &opts(), &HashSet::from([10]));
        assert!(matches!(det.health, Health::StructureChanged(_)));
    }

    #[test]
    fn missing_slot_warning_survives_hiding() {
        let mut snap = kakao_26_10();
        snap.windows[0].children.retain(|c| c.hwnd != 4);
        let det = detect(&snap, &Rules::builtin(), &opts(), &none());
        assert!(matches!(det.health, Health::StructureChanged(_)));

        snap.windows[1].visible = false;
        let det = detect(&snap, &Rules::builtin(), &opts(), &HashSet::from([10]));
        assert!(matches!(det.health, Health::StructureChanged(_)));
    }

    #[test]
    fn hidden_ad_popup_never_shown_is_not_a_warning() {
        // 광고가 한 번도 안 나온 상태(팝업이 원래 숨겨져 있음)에서 광고 자리가 없으면 경고하지 않는다.
        let mut snap = kakao_26_10();
        snap.windows[0].children.retain(|c| c.hwnd != 4);
        snap.windows[1].visible = false;
        let det = detect(&snap, &Rules::builtin(), &opts(), &none());
        assert_eq!(det.health, Health::Ok);
    }

    #[test]
    fn minimized_main_does_nothing() {
        let mut snap = kakao_26_10();
        snap.windows[0].style |= 0x2000_0000;
        let det = detect(&snap, &Rules::builtin(), &opts(), &none());
        assert!(det.plan.is_empty());
        assert_eq!(det.health, Health::Ok);
    }

    #[test]
    fn thresholds_scale_with_dpi() {
        // 150% 배율: 광고 자리 250px. 96 DPI 기준 상한(200)이면 거부되지만 환산하면 허용(300).
        let mut snap = kakao_26_10();
        let main = &mut snap.windows[0];
        main.dpi = 144;
        main.client.bottom = 104 + 30 + 517 + 1 + 250;
        main.children[2].rect = Rect::new(-538, main.client.bottom - 250, -148, main.client.bottom);
        let det = detect(&snap, &Rules::builtin(), &opts(), &none());
        assert_eq!(det.slot, Some(4));
    }

    // ---- 되돌리기 ----

    fn applied() -> ProcessSnapshot {
        let mut snap = kakao_26_10();
        for action in detect(&snap, &Rules::builtin(), &opts(), &none()).plan {
            apply_to_snapshot(&mut snap, &action);
        }
        snap
    }

    fn hints() -> RestoreHints {
        RestoreHints {
            hidden_ads: HashSet::from([10]),
            hidden_slot: Some(4),
            touched_views: HashSet::from([2, 3]),
            layout_gap: Some(LayoutGap { px: 1, dpi: 96 }),
        }
    }

    #[test]
    fn restore_round_trip_returns_to_original() {
        let original = kakao_26_10();
        let mut snap = applied();
        for action in restore_plan(&snap, &Rules::builtin(), &hints()) {
            apply_to_snapshot(&mut snap, &action);
        }
        let pick = |s: &ProcessSnapshot| {
            let m = &s.windows[0];
            (m.children[0].rect, m.children[1].rect, m.children[2].visible, s.windows[1].visible)
        };
        assert_eq!(pick(&snap), pick(&original));
    }

    #[test]
    fn restore_adopts_leftover_from_previous_run() {
        // 기록이 없어도(이전 실행이 강제 종료됨) 늘어난 모양을 보고 광고 자리·콘텐츠를 되돌린다.
        let snap = applied();
        let plan = restore_plan(&snap, &Rules::builtin(), &RestoreHints::default());
        assert!(plan.contains(&Action::Show { hwnd: 4, target: Target::AdSlot }));
        assert!(plan.contains(&shrink(2, 652 - 1 - 134)));
        // 누가 숨겼는지 모르는 광고 팝업은 건드리지 않는다.
        assert!(!plan.iter().any(|a| a.hwnd() == 10));
    }

    #[test]
    fn restore_uses_current_slot_position_after_resize() {
        // 적용 후 창이 100px 커졌다: 원래 높이를 기억해 두는 방식이면 틀리지만, 현재 광고 자리 기준이면 맞다.
        let mut snap = applied();
        let main = &mut snap.windows[0];
        main.client.bottom += 100;
        main.rect.bottom += 100;
        main.children[2].rect = Rect::new(-538, 752, -148, 852);
        main.children[0].rect.bottom = 852;
        let plan = restore_plan(&snap, &Rules::builtin(), &hints());
        assert!(plan.contains(&shrink(2, 752 - 1 - 134)));
    }

    #[test]
    fn restore_works_while_main_minimized() {
        // 최소화: 클라이언트 영역이 비고 창 전체가 화면 밖(-32000)으로 간다. 자식끼리의 상대 위치는 유지된다.
        let mut snap = applied();
        let shift = |r: &mut Rect| {
            r.left -= 31_461;
            r.right -= 31_461;
            r.top -= 32_103;
            r.bottom -= 32_103;
        };
        let main = &mut snap.windows[0];
        main.style |= 0x2000_0000;
        main.client = Rect::new(-32_000, -32_000, -32_000, -32_000);
        shift(&mut main.rect);
        for c in &mut main.children {
            shift(&mut c.rect);
        }
        let plan = restore_plan(&snap, &Rules::builtin(), &hints());
        assert!(plan.contains(&Action::Show { hwnd: 4, target: Target::AdSlot }), "{plan:?}");
        assert!(plan.contains(&shrink(2, 652 - 1 - 134)));
        assert!(plan.contains(&shrink(3, 652 - 1 - 134)));
        assert!(!plan.iter().any(|a| a.hwnd() == 10), "최소화 중에는 광고 창을 띄우지 않음");
    }

    #[test]
    fn layout_gap_follows_dpi_change() {
        let gap = LayoutGap { px: 1, dpi: 96 };
        assert_eq!(gap.at_dpi(96), 1);
        assert_eq!(gap.at_dpi(192), 2);
        assert_eq!(LayoutGap { px: 2, dpi: 144 }.at_dpi(144), 2, "같은 DPI면 반올림 오차 없이 그대로");
    }

    #[test]
    fn restore_does_not_show_ad_when_main_hidden_or_minimized() {
        for hide in [true, false] {
            let mut snap = applied();
            if hide {
                snap.windows[0].visible = false;
            } else {
                snap.windows[0].style |= 0x2000_0000;
            }
            let plan = restore_plan(&snap, &Rules::builtin(), &hints());
            assert!(!plan.iter().any(|a| a.hwnd() == 10), "광고 창만 떠다니면 안 됨 (hide={hide})");
        }
    }

    #[test]
    fn restore_leaves_untouched_layout_alone() {
        let plan = restore_plan(&kakao_26_10(), &Rules::builtin(), &RestoreHints::default());
        assert!(plan.is_empty(), "{plan:?}");
    }

    /// 테스트용: 동작을 스냅샷에 반영한다 (실제 Win32 적용을 흉내).
    fn apply_to_snapshot(snap: &mut ProcessSnapshot, action: &Action) {
        fn walk(node: &mut WindowNode, action: &Action) {
            match *action {
                Action::Hide { hwnd, .. } if node.hwnd == hwnd => node.visible = false,
                Action::Show { hwnd, .. } if node.hwnd == hwnd => node.visible = true,
                Action::Resize { hwnd, width, height, .. } if node.hwnd == hwnd => {
                    node.rect =
                        Rect::new(node.rect.left, node.rect.top, node.rect.left + width, node.rect.top + height);
                }
                _ => {}
            }
            for c in &mut node.children {
                walk(c, action);
            }
        }
        for top in &mut snap.windows {
            walk(top, action);
        }
    }
}
