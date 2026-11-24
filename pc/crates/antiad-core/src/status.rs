//! 트레이에 표시할 상태 판정과 문구.

use crate::detect::Health;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaitReason {
    /// 카카오톡이 실행 중이 아님.
    NotRunning,
    /// 실행 중이지만 메인 화면이 아직 없음 (로그인 화면 등).
    MainWindowNotReady,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WarnKind {
    /// 카톡 업데이트 등으로 창 구조를 인식하지 못함.
    StructureChanged,
    /// 창 조작이 반영되지 않음 (카톡이 관리자 권한으로 실행 중 등).
    ApplyFailed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Active,
    Waiting(WaitReason),
    Paused,
    Warning(WarnKind),
}

/// 한 번의 관찰 결과 (1초마다).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Observation {
    pub enabled: bool,
    pub kakao_running: bool,
    /// 실행 중인 카톡 프로세스들의 상태 중 가장 나쁜 것.
    pub health: Option<Health>,
    pub apply_failing: bool,
}

/// "확인 필요"는 이 횟수만큼 연속으로 관찰돼야 표시한다 (카톡 시작·로그인 중 일시적 상태 무시).
pub const WARNING_DEBOUNCE: u32 = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Update {
    pub changed: bool,
    /// 띄울 Windows 알림 (제목, 본문). "확인 필요"에 들어갈 때 한 번만.
    pub notify: Option<(String, String)>,
}

#[derive(Debug)]
pub struct StatusTracker {
    current: Status,
    warning_streak: u32,
    last_notified: Option<WarnKind>,
}

impl Default for StatusTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl StatusTracker {
    pub fn new() -> Self {
        Self { current: Status::Waiting(WaitReason::NotRunning), warning_streak: 0, last_notified: None }
    }

    pub fn current(&self) -> Status {
        self.current
    }

    pub fn update(&mut self, obs: &Observation) -> Update {
        if !obs.kakao_running {
            // 카톡을 다시 켜면 같은 경고라도 다시 알린다.
            self.last_notified = None;
        }
        let raw = classify(obs);
        let next = match raw {
            Status::Warning(kind) => {
                self.warning_streak += 1;
                if self.warning_streak >= WARNING_DEBOUNCE { Status::Warning(kind) } else { self.current }
            }
            other => {
                self.warning_streak = 0;
                other
            }
        };

        let changed = next != self.current;
        self.current = next;

        let notify = match next {
            Status::Warning(kind) if changed && self.last_notified != Some(kind) => {
                self.last_notified = Some(kind);
                Some(notification(kind))
            }
            _ => None,
        };
        Update { changed, notify }
    }
}

fn classify(obs: &Observation) -> Status {
    if !obs.enabled {
        return Status::Paused;
    }
    if !obs.kakao_running {
        return Status::Waiting(WaitReason::NotRunning);
    }
    if obs.apply_failing {
        return Status::Warning(WarnKind::ApplyFailed);
    }
    match obs.health {
        Some(Health::Ok) => Status::Active,
        Some(Health::StructureChanged(_)) => Status::Warning(WarnKind::StructureChanged),
        Some(Health::NoMainWindow) | None => Status::Waiting(WaitReason::MainWindowNotReady),
    }
}

/// 여러 프로세스의 상태 중 가장 나쁜 것을 고른다.
pub fn worst_health<'a>(items: impl IntoIterator<Item = &'a Health>) -> Option<Health> {
    fn rank(h: &Health) -> u8 {
        match h {
            Health::NoMainWindow => 0,
            Health::Ok => 1,
            Health::StructureChanged(_) => 2,
        }
    }
    items.into_iter().max_by_key(|h| rank(h)).cloned()
}

fn warn_text(kind: WarnKind) -> &'static str {
    match kind {
        WarnKind::StructureChanged => "카톡 구조 변경 감지",
        WarnKind::ApplyFailed => "카톡 창 조작 실패",
    }
}

/// 트레이 아이콘 툴팁 (Windows 제한: 127자).
pub fn tooltip(status: Status, hidden: u64) -> String {
    match status {
        Status::Active => format!("KakaoAntiAD · 차단 중 · 광고 {hidden}건 숨김"),
        Status::Waiting(WaitReason::NotRunning) => "KakaoAntiAD · 카카오톡 대기 중".into(),
        Status::Waiting(WaitReason::MainWindowNotReady) => "KakaoAntiAD · 카카오톡 메인 화면 대기 중".into(),
        Status::Paused => "KakaoAntiAD · 일시정지됨".into(),
        Status::Warning(kind) => format!("KakaoAntiAD · 확인 필요: {}", warn_text(kind)),
    }
}

/// 트레이 메뉴 첫 줄.
pub fn menu_headline(status: Status, hidden: u64) -> String {
    match status {
        Status::Active => format!("상태: 차단 중 (광고 {hidden}건 숨김)"),
        Status::Waiting(WaitReason::NotRunning) => "상태: 대기 (카카오톡 꺼짐)".into(),
        Status::Waiting(WaitReason::MainWindowNotReady) => "상태: 대기 (카카오톡 메인 화면 아님)".into(),
        Status::Paused => "상태: 일시정지됨".into(),
        Status::Warning(kind) => format!("상태: 확인 필요 ({})", warn_text(kind)),
    }
}

fn notification(kind: WarnKind) -> (String, String) {
    let body = match kind {
        WarnKind::StructureChanged => {
            "카카오톡 업데이트로 화면 구조가 바뀐 것 같습니다. 트레이 메뉴의 '진단 덤프 저장'으로 현재 구조를 저장해 주세요."
        }
        WarnKind::ApplyFailed => {
            "카카오톡 창을 조작하지 못했습니다. 카카오톡이 관리자 권한으로 실행 중이면 일반 권한으로 다시 실행해 주세요."
        }
    };
    ("KakaoAntiAD 확인 필요".into(), body.into())
}

/// "3초 전" 같은 경과 시간 문구.
pub fn ago(secs: u64) -> String {
    match secs {
        0..=59 => format!("{secs}초 전"),
        60..=3599 => format!("{}분 전", secs / 60),
        _ => format!("{}시간 전", secs / 3600),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obs(enabled: bool, running: bool, health: Option<Health>) -> Observation {
        Observation { enabled, kakao_running: running, health, apply_failing: false }
    }

    #[test]
    fn basic_transitions() {
        let mut t = StatusTracker::new();
        assert_eq!(t.current(), Status::Waiting(WaitReason::NotRunning));

        let u = t.update(&obs(true, true, Some(Health::Ok)));
        assert!(u.changed);
        assert_eq!(t.current(), Status::Active);

        let u = t.update(&obs(true, true, Some(Health::Ok)));
        assert!(!u.changed);

        t.update(&obs(false, true, Some(Health::Ok)));
        assert_eq!(t.current(), Status::Paused);

        t.update(&obs(true, false, None));
        assert_eq!(t.current(), Status::Waiting(WaitReason::NotRunning));

        t.update(&obs(true, true, Some(Health::NoMainWindow)));
        assert_eq!(t.current(), Status::Waiting(WaitReason::MainWindowNotReady));
    }

    #[test]
    fn warning_is_debounced_and_notified_once() {
        let mut t = StatusTracker::new();
        t.update(&obs(true, true, Some(Health::Ok)));
        let bad = obs(true, true, Some(Health::StructureChanged("x".into())));

        for _ in 1..WARNING_DEBOUNCE {
            let u = t.update(&bad);
            assert_eq!(t.current(), Status::Active, "디바운스 중에는 이전 상태 유지");
            assert!(u.notify.is_none());
        }
        let u = t.update(&bad);
        assert_eq!(t.current(), Status::Warning(WarnKind::StructureChanged));
        assert!(u.notify.is_some());

        // 같은 경고가 깜빡여도 다시 알리지 않는다.
        t.update(&obs(true, true, Some(Health::Ok)));
        for _ in 0..WARNING_DEBOUNCE {
            assert!(t.update(&bad).notify.is_none());
        }

        // 카톡을 껐다 켜면 다시 알린다.
        t.update(&obs(true, false, None));
        let mut notified = false;
        for _ in 0..WARNING_DEBOUNCE {
            notified |= t.update(&bad).notify.is_some();
        }
        assert!(notified);
    }

    #[test]
    fn transient_warning_is_ignored() {
        let mut t = StatusTracker::new();
        t.update(&obs(true, true, Some(Health::Ok)));
        t.update(&obs(true, true, Some(Health::StructureChanged("x".into()))));
        t.update(&obs(true, true, Some(Health::Ok)));
        assert_eq!(t.current(), Status::Active);
    }

    #[test]
    fn apply_failure_wins_over_health() {
        let mut t = StatusTracker::new();
        let o = Observation { apply_failing: true, ..obs(true, true, Some(Health::Ok)) };
        for _ in 0..WARNING_DEBOUNCE {
            t.update(&o);
        }
        assert_eq!(t.current(), Status::Warning(WarnKind::ApplyFailed));
    }

    #[test]
    fn worst_health_picks_most_severe() {
        let hs = [Health::Ok, Health::StructureChanged("a".into()), Health::NoMainWindow];
        assert!(matches!(worst_health(&hs), Some(Health::StructureChanged(_))));
        assert_eq!(worst_health(&[Health::NoMainWindow, Health::Ok]), Some(Health::Ok));
        assert_eq!(worst_health(&[]), None);
    }

    #[test]
    fn tooltips_fit_windows_limit() {
        let all = [
            Status::Active,
            Status::Waiting(WaitReason::NotRunning),
            Status::Waiting(WaitReason::MainWindowNotReady),
            Status::Paused,
            Status::Warning(WarnKind::StructureChanged),
            Status::Warning(WarnKind::ApplyFailed),
        ];
        for s in all {
            assert!(tooltip(s, u64::MAX).encode_utf16().count() < 128, "{s:?}");
        }
        assert_eq!(tooltip(Status::Active, 12), "KakaoAntiAD · 차단 중 · 광고 12건 숨김");
    }

    #[test]
    fn ago_formats() {
        assert_eq!(ago(3), "3초 전");
        assert_eq!(ago(125), "2분 전");
        assert_eq!(ago(7200), "2시간 전");
    }
}
