//! 트레이 상주 앱: 메시지 루프, 카톡 감지, 적용, 상태 표시, 메뉴 명령.
//!
//! 흐름
//! - 1초 타이머: 카톡 프로세스 탐색(새로 뜨면 이벤트 훅 설치) → 스냅샷 → 판별 → 적용 → 트레이 상태 갱신
//! - 이벤트 훅: 카톡 창이 나타나거나 움직이면 30ms 뒤 스냅샷 → 판별 → 적용 (광고가 다시 뜨면 즉시 숨김)
//! - 판별 결과는 "현재와 목표의 차이"만 담으므로, 이미 적용된 상태에서는 아무 일도 하지 않는다.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use antiad_core::detect::{Action, Health, LayoutGap, Options, RestoreHints, Target, detect, find_main, restore_plan};
use antiad_core::model::{ProcessSnapshot, WindowNode};
use antiad_core::rules::Rules;
use antiad_core::status::{Observation, Status, StatusTracker, ago, menu_headline, tooltip, worst_health};
use antiad_icon::IconKind;
use tracing::{debug, info, warn};
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::OpenMutexW;
use windows_sys::Win32::UI::Accessibility::HWINEVENTHOOK;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW, GetCursorPos, GetMessageW,
    KillTimer, MSG, PostMessageW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SetTimer,
    TranslateMessage, WM_APP, WM_CLOSE, WM_CONTEXTMENU, WM_DESTROY, WM_DPICHANGED, WM_ENDSESSION, WM_LBUTTONUP,
    WM_RBUTTONUP, WM_TIMER, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_POPUP,
};

use crate::autostart;
use crate::config::{self, Config};
use crate::diag;
use crate::tray::{MenuItem, Tray, WM_TRAY, popup_menu};
use crate::win::apply::{self, Applied};
use crate::win::{self, hook, snapshot, wide};

const CLASS_NAME: &str = "KakaoAntiAD.Tray";
const INSTANCE_MUTEX: &str = "Local\\KakaoAntiAD.Instance";

const WM_APP_QUIT: u32 = WM_APP + 2;
const WM_APP_ALREADY_RUNNING: u32 = WM_APP + 3;

const TIMER_TICK: usize = 1;
/// 다른 처리 중에 들어온 종료·트레이 재등록 요청을 잠시 뒤 처리하는 타이머.
const TIMER_DEFERRED: usize = 3;
const DEFERRED_MS: u32 = 50;
const TICK_MS: u32 = 1000;
/// 같은 계획이 이만큼 연속(초)으로 남아 있으면 적용이 먹히지 않는 것으로 본다.
const STUCK_LIMIT: u32 = 5;

// NOTIFYICON_VERSION_4 콜백 이벤트
const NIN_SELECT: u32 = 0x0400;
const NIN_KEYSELECT: u32 = 0x0401;

const ID_ENABLED: u32 = 100;
const ID_PROMO: u32 = 101;
const ID_AUTOSTART: u32 = 102;
const ID_DUMP: u32 = 200;
const ID_LOGS: u32 = 201;
const ID_EXIT: u32 = 300;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static DEFERRED_QUIT: AtomicBool = AtomicBool::new(false);
static DEFERRED_READD: AtomicBool = AtomicBool::new(false);
/// 종료 중: 더 이상 카톡 화면을 바꾸지 않는다 (되돌리기만 한다).
static STOPPING: AtomicBool = AtomicBool::new(false);
/// 앱 상태를 빌릴 수 없을 때(세션 종료가 다른 처리 중에 끼어든 경우) 되돌리기에 쓸 규칙.
static RULES: OnceLock<Rules> = OnceLock::new();

fn stopping() -> bool {
    STOPPING.load(Ordering::SeqCst)
}

/// 앱 상태를 빌려 작업한다. 이미 빌린 중(재진입)이면 건너뛴다.
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|cell| {
        let mut slot = cell.try_borrow_mut().ok()?;
        slot.as_mut().map(f)
    })
}

/// 앱 상태를 다른 처리가 빌리고 있는 중인지 (셸 호출 중 중첩된 메시지 처리 등).
fn app_busy() -> bool {
    APP.with(|cell| cell.try_borrow_mut().is_err())
}

/// 카톡 프로세스 하나에 대한 추적 상태.
struct Session {
    pid: u32,
    hooks: Vec<HWINEVENTHOOK>,
    version: Option<String>,
    health: Health,
    /// 직전에 인식한 메인 창 (메인 화면이 사라지거나 바뀌는 것을 알아채기 위해).
    main: Option<u64>,
    /// 이번 실행이 건드린 창. 끄거나 종료할 때 원래 상태로 확정하는 데 쓴다 ([`RestoreHints`]).
    hidden_ads: HashSet<u64>,
    hidden_slot: Option<u64>,
    touched_views: HashSet<u64>,
    /// "광고가 나온 적 있음" 판단용. 메인 화면이 바뀌면 비운다(로그아웃 때 잘못된 경고 방지).
    ads_seen: HashSet<u64>,
    /// 관찰한 카톡 원래 레이아웃 간격 (콘텐츠 하단 ~ 광고 자리 상단).
    layout_gap: Option<LayoutGap>,
    last_tick_plan: Vec<Action>,
    stuck_ticks: u32,
    api_failed: bool,
}

impl Session {
    fn new(pid: u32) -> Self {
        let version = snapshot::process_exe_path(pid).and_then(|p| snapshot::file_version(&p));
        let hooks = hook::install(pid);
        info!(pid, version = ?version, hooks = hooks.len(), "카카오톡 감지");
        Self {
            pid,
            hooks,
            version,
            health: Health::NoMainWindow,
            main: None,
            hidden_ads: HashSet::new(),
            hidden_slot: None,
            touched_views: HashSet::new(),
            ads_seen: HashSet::new(),
            layout_gap: None,
            last_tick_plan: Vec::new(),
            stuck_ticks: 0,
            api_failed: false,
        }
    }

    /// 사라진 창의 기록을 버리고(핸들 값이 다른 창에 재사용될 수 있음), 메인 화면이 바뀌었는지 반영한다.
    fn prune(&mut self, snap: &ProcessSnapshot, main_now: Option<u64>) {
        fn walk(n: &WindowNode, out: &mut HashSet<u64>) {
            out.insert(n.hwnd);
            for c in &n.children {
                walk(c, out);
            }
        }
        let mut alive = HashSet::new();
        for w in &snap.windows {
            walk(w, &mut alive);
        }
        self.hidden_ads.retain(|h| alive.contains(h));
        self.ads_seen.retain(|h| alive.contains(h));
        self.touched_views.retain(|h| alive.contains(h));
        if self.hidden_slot.is_some_and(|h| !alive.contains(&h)) {
            self.hidden_slot = None;
        }
        // 로그아웃·다른 PC 로그인 등으로 메인 화면이 사라지거나 바뀌면, 그전에 숨긴 광고는 "구조 변경"
        // 판단에서 뺀다. 카톡 업데이트는 새 프로세스로 뜨므로 새 세션에서 따로 판단된다.
        if self.main.is_some() && main_now != self.main {
            self.ads_seen.clear();
        }
        self.main = main_now;
    }

    /// 이번 실행이 건드린 창을 모두 원래 상태로 확정한다 (끄기·종료 때 한 번).
    fn restore(&mut self, rules: &Rules) {
        let snap = snapshot::capture(self.pid);
        let hints = RestoreHints {
            hidden_ads: std::mem::take(&mut self.hidden_ads),
            hidden_slot: self.hidden_slot.take(),
            touched_views: std::mem::take(&mut self.touched_views),
            layout_gap: self.layout_gap,
        };
        self.run_restore(&snap, rules, &hints);
        self.ads_seen.clear();
        self.last_tick_plan.clear();
        self.stuck_ticks = 0;
        self.api_failed = false;
    }

    /// 차단을 끈 동안 매 주기: 기록 없이 모양만 보고 남은 흔적을 되돌린다 (없으면 아무것도 안 함).
    /// 끄는 순간 카톡이 최소화돼 있었거나 이전 실행이 남긴 흔적도 결국 되돌아온다.
    fn restore_leftovers(&mut self, snap: &ProcessSnapshot, rules: &Rules) {
        let hints = RestoreHints { layout_gap: self.layout_gap, ..Default::default() };
        self.run_restore(snap, rules, &hints);
    }

    /// (카톡은 창 크기가 실제로 바뀔 때만, 그것도 보이는 뷰만 레이아웃을 다시 잡으므로 직접 되돌린다.)
    fn run_restore(&self, snap: &ProcessSnapshot, rules: &Rules, hints: &RestoreHints) {
        for action in restore_plan(snap, rules, hints) {
            let result = apply::execute(&action, self.pid);
            info!(pid = self.pid, ?action, ?result, "되돌리기");
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        hook::uninstall(&self.hooks);
    }
}

struct App {
    rules: Rules,
    config: Config,
    tracker: StatusTracker,
    tray: Tray,
    sessions: BTreeMap<u32, Session>,
    exe_cache: HashMap<u32, bool>,
    hidden_count: u64,
    last_apply: Option<Instant>,
}

impl App {
    fn tick(&mut self) {
        if stopping() {
            return;
        }
        self.discover();
        self.process(true);
        self.refresh_status();
    }

    /// 카톡 프로세스가 새로 뜨거나 종료된 것을 반영한다.
    fn discover(&mut self) {
        let pids = snapshot::find_kakao_pids(&self.rules.main, &mut self.exe_cache);
        self.sessions.retain(|pid, _| {
            let alive = pids.contains(pid);
            if !alive {
                info!(pid, "카카오톡 종료 감지");
            }
            alive
        });
        for pid in pids {
            self.sessions.entry(pid).or_insert_with(|| Session::new(pid));
        }
    }

    /// 스냅샷 → 판별 → 적용. `from_tick`이면 적용 실패(고착) 판정도 갱신한다.
    fn process(&mut self, from_tick: bool) {
        if stopping() {
            return;
        }
        let opts = Options { hide_promo: self.config.hide_promo };
        for s in self.sessions.values_mut() {
            let snap = snapshot::capture(s.pid);
            s.prune(&snap, find_main(&snap, &self.rules).map(|m| m.hwnd));
            let det = detect(&snap, &self.rules, &opts, &s.ads_seen);
            if let Some(gap) = det.layout_gap {
                s.layout_gap = Some(gap);
            }
            if det.health != s.health {
                info!(pid = s.pid, health = ?det.health, "인식 상태 변화");
                s.health = det.health.clone();
            }
            if !self.config.enabled {
                s.restore_leftovers(&snap, &self.rules);
                continue;
            }

            let mut failed = false;
            for action in &det.plan {
                if stopping() {
                    // 세션 종료 처리가 중간에 끼어들었다: 되돌린 화면을 다시 바꾸지 않는다.
                    return;
                }
                match apply::execute(action, s.pid) {
                    Applied::Ok => {
                        debug!(pid = s.pid, ?action, "적용");
                        self.last_apply = Some(Instant::now());
                        match *action {
                            Action::Hide { hwnd, target: Target::AdPopup } => {
                                s.hidden_ads.insert(hwnd);
                                s.ads_seen.insert(hwnd);
                                self.hidden_count += 1;
                            }
                            Action::Hide { hwnd, target: Target::AdSlot } => s.hidden_slot = Some(hwnd),
                            Action::Resize { hwnd, target: Target::ContentView, .. } => {
                                s.touched_views.insert(hwnd);
                            }
                            _ => {}
                        }
                    }
                    Applied::Gone => {}
                    Applied::Failed(code) => {
                        failed = true;
                        debug!(pid = s.pid, ?action, code, "적용 실패");
                    }
                }
            }
            s.api_failed = failed;
            if from_tick {
                if !det.plan.is_empty() && det.plan == s.last_tick_plan {
                    s.stuck_ticks += 1;
                } else {
                    s.stuck_ticks = 0;
                }
                s.last_tick_plan = det.plan;
            }
        }
    }

    fn refresh_status(&mut self) {
        let obs = Observation {
            enabled: self.config.enabled,
            kakao_running: !self.sessions.is_empty(),
            health: worst_health(self.sessions.values().map(|s| &s.health)),
            apply_failing: self.sessions.values().any(|s| s.api_failed || s.stuck_ticks >= STUCK_LIMIT),
        };
        let update = self.tracker.update(&obs);
        let status = self.tracker.current();
        if update.changed {
            info!(?status, "트레이 상태 변경");
        }
        self.tray.set(icon_kind(status), &tooltip(status, self.hidden_count));
        if let Some((title, body)) = update.notify {
            warn!(%body, "사용자 알림");
            self.tray.balloon(&title, &body);
        }
    }

    fn restore_all(&mut self) {
        for s in self.sessions.values_mut() {
            s.restore(&self.rules);
        }
    }

    fn menu(&self) -> Vec<MenuItem> {
        let status = self.tracker.current();
        let detail = match self.sessions.values().next() {
            None => "카카오톡이 실행되면 자동으로 차단합니다".to_string(),
            Some(s) => {
                let version = s.version.as_deref().unwrap_or("(버전 알 수 없음)");
                match self.last_apply {
                    Some(t) => format!("카카오톡 {version} · 마지막 적용 {}", ago(t.elapsed().as_secs())),
                    None => format!("카카오톡 {version}"),
                }
            }
        };
        let (autostart_text, autostart_on) = match autostart::state() {
            autostart::State::On => ("Windows 시작 시 실행", true),
            autostart::State::Off => ("Windows 시작 시 실행", false),
            autostart::State::DisabledByUser => ("Windows 시작 시 실행 (작업 관리자에서 꺼짐)", false),
        };
        vec![
            MenuItem::Label(menu_headline(status, self.hidden_count)),
            MenuItem::Label(detail),
            MenuItem::Separator,
            MenuItem::Check { id: ID_ENABLED, text: "광고 차단 켜기".into(), checked: self.config.enabled },
            MenuItem::Check {
                id: ID_PROMO, text: "프로모션 말풍선 숨기기".into(), checked: self.config.hide_promo
            },
            MenuItem::Check { id: ID_AUTOSTART, text: autostart_text.into(), checked: autostart_on },
            MenuItem::Separator,
            MenuItem::Item { id: ID_DUMP, text: "진단 덤프 저장".into() },
            MenuItem::Item { id: ID_LOGS, text: "로그 폴더 열기".into() },
            MenuItem::Separator,
            MenuItem::Item { id: ID_EXIT, text: "종료".into() },
        ]
    }

    /// 메뉴 명령 처리. 종료해야 하면 true.
    fn on_command(&mut self, id: u32) -> bool {
        match id {
            ID_ENABLED => {
                self.config.enabled = !self.config.enabled;
                config::save(&self.config);
                info!(enabled = self.config.enabled, "광고 차단 켜기/끄기");
                if self.config.enabled {
                    self.process(false);
                } else {
                    self.restore_all();
                }
                self.refresh_status();
            }
            ID_PROMO => {
                self.config.hide_promo = !self.config.hide_promo;
                config::save(&self.config);
                info!(hide_promo = self.config.hide_promo, "프로모션 말풍선 숨기기");
            }
            ID_AUTOSTART => self.toggle_autostart(),
            ID_DUMP => match diag::dump(&self.rules, None) {
                Ok(path) => {
                    info!(path = %path.display(), "진단 덤프 저장");
                    win::reveal_in_explorer(&path);
                }
                Err(e) => {
                    warn!(error = %e, "진단 덤프 실패");
                    self.tray.balloon("KakaoAntiAD", &format!("진단 덤프를 저장하지 못했습니다: {e}"));
                }
            },
            ID_LOGS => win::shell_open(&config::logs_dir().to_string_lossy(), None),
            ID_EXIT => return true,
            _ => {}
        }
        false
    }

    fn toggle_autostart(&mut self) {
        match autostart::state() {
            autostart::State::On => {
                if let Err(code) = autostart::disable() {
                    warn!(code, "자동 실행 해제 실패");
                }
            }
            autostart::State::Off => match std::env::current_exe() {
                Ok(exe) => {
                    if let Err(code) = autostart::enable(&exe) {
                        warn!(code, "자동 실행 등록 실패");
                    }
                }
                Err(e) => warn!(error = %e, "실행 파일 경로를 알 수 없음"),
            },
            autostart::State::DisabledByUser => {
                // 사용자가 작업 관리자에서 끈 것은 거기서 다시 켜게 한다.
                self.tray.info("KakaoAntiAD", "작업 관리자 › 시작 앱에서 'KakaoAntiAD'를 '사용'으로 바꿔 주세요.");
                win::shell_open("taskmgr.exe", Some("/0 /startup"));
            }
        }
        info!(state = ?autostart::state(), "자동 실행 설정");
    }

    fn shutdown(&mut self) {
        STOPPING.store(true, Ordering::SeqCst);
        // 꺼져 있어도 되돌린다: 끌 때 못 되돌린 것(최소화 등)이 남아 있을 수 있다. 할 일이 없으면 아무것도 안 한다.
        self.restore_all();
        self.sessions.clear();
        self.tray.remove();
        config::save(&self.config);
        info!("종료");
    }
}

fn icon_kind(status: Status) -> IconKind {
    match status {
        Status::Active => IconKind::Active,
        Status::Waiting(_) => IconKind::Waiting,
        Status::Paused => IconKind::Paused,
        Status::Warning(_) => IconKind::Warning,
    }
}

fn find_running_instance() -> HWND {
    let class = wide(CLASS_NAME);
    // SAFETY: NUL로 끝나는 클래스 이름, 창 이름은 무시.
    unsafe { FindWindowW(class.as_ptr(), null()) }
}

/// 인스턴스가 살아 있는지 (단일 실행 뮤텍스가 있는지). 프로세스가 끝나면 뮤텍스도 사라진다.
fn instance_alive() -> bool {
    const SYNCHRONIZE: u32 = 0x0010_0000;
    let name = wide(INSTANCE_MUTEX);
    // SAFETY: 이름 있는 뮤텍스를 조회만 하고 핸들은 바로 닫는다.
    unsafe {
        let h = OpenMutexW(SYNCHRONIZE, 0, name.as_ptr());
        if h.is_null() {
            return false;
        }
        CloseHandle(h);
        true
    }
}

/// `--quit`: 실행 중인 인스턴스에 종료를 요청하고 실제로 끝날 때까지 최대 10초 기다린다.
/// 막 시작하는 중이라 창이 아직 없으면(뮤텍스만 있음) 창이 생길 때까지 기다렸다가 요청한다.
pub fn request_quit() -> i32 {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut requested = false;
    while Instant::now() < deadline {
        if !instance_alive() {
            return 0;
        }
        if !requested {
            let h = find_running_instance();
            if !h.is_null() {
                // SAFETY: 다른 프로세스의 우리 창에 메시지를 게시할 뿐이다.
                unsafe { PostMessageW(h, WM_APP_QUIT, 0, 0) };
                requested = true;
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    1
}

/// `--cleanup`: 제거 프로그램(MSI·install.ps1)이 파일을 지우기 전에 부른다.
/// 실행 중인 인스턴스를 정상 종료시키고(카톡 화면 복구), 자동 실행 등록과 설정 파일을 지운다.
/// 규칙 덮어쓰기·로그·덤프는 남긴다(완전 삭제는 install.ps1 -Purge).
pub fn cleanup() -> i32 {
    let _log_guard = crate::logging::init();
    let quit = request_quit();
    if quit != 0 {
        warn!("제거 정리: 실행 중인 인스턴스가 종료되지 않음");
    }
    let autostart_ok = autostart::disable().map_err(|code| warn!(code, "제거 정리: 자동 실행 해제 실패")).is_ok();
    let config_ok = config::remove().map_err(|e| warn!(error = %e, "제거 정리: 설정 삭제 실패")).is_ok();
    info!(quit, autostart_ok, config_ok, "제거 정리");
    if quit == 0 && autostart_ok && config_ok { 0 } else { 1 }
}

pub fn run() -> i32 {
    win::set_dpi_awareness();
    let _log_guard = crate::logging::init();

    let Some(_instance) = win::SingleInstance::acquire(INSTANCE_MUTEX) else {
        let h = find_running_instance();
        if !h.is_null() {
            // SAFETY: 기존 인스턴스 창에 알림 요청을 게시한다.
            unsafe { PostMessageW(h, WM_APP_ALREADY_RUNNING, 0, 0) };
        }
        return 0;
    };
    info!(version = env!("CARGO_PKG_VERSION"), "시작");

    let (config, first_run) = config::load();
    // 첫 실행 판정은 설정 파일 유무로 한다. 설정을 저장하지 못하면 매번 "첫 실행"이 되어
    // 사용자가 끈 자동 실행을 다시 켜 버리므로, 저장에 성공했을 때만 등록한다.
    let register = first_run && config::save(&config);
    if first_run && !register {
        warn!("설정을 저장하지 못해 자동 실행 등록을 건너뜀");
    }
    // 시스템 설정을 조용히 바꾸지 않도록, 자동 실행을 등록했으면 트레이 알림으로 알린다.
    let mut announce_autostart = false;
    match std::env::current_exe() {
        Ok(exe) if register => match autostart::enable(&exe) {
            Ok(()) => {
                info!(exe = %exe.display(), "첫 실행: 자동 실행 등록");
                announce_autostart = true;
            }
            Err(code) => warn!(code, "첫 실행: 자동 실행 등록 실패"),
        },
        Ok(exe) => match autostart::sync_path(&exe) {
            Ok(true) => info!(exe = %exe.display(), "자동 실행 경로 갱신"),
            Ok(false) => {}
            Err(code) => warn!(code, "자동 실행 경로 갱신 실패"),
        },
        Err(e) => warn!(error = %e, "실행 파일 경로를 알 수 없음"),
    }
    let rules = config::load_rules();
    let _ = RULES.set(rules.clone());

    let Some(hwnd) = create_window() else {
        warn!("메시지 창 생성 실패");
        return 1;
    };
    hook::set_target(hwnd);
    let taskbar_created = wide("TaskbarCreated");
    // SAFETY: NUL로 끝나는 메시지 이름.
    TASKBAR_CREATED.store(unsafe { RegisterWindowMessageW(taskbar_created.as_ptr()) }, Ordering::SeqCst);

    let tracker = StatusTracker::new();
    let initial = tracker.current();
    let mut tray = Tray::new(hwnd, icon_kind(initial), &tooltip(initial, 0));
    if !tray.add() {
        // 탐색기가 아직 준비되지 않았을 수 있다 (로그인 직후). TaskbarCreated 때 다시 등록된다.
        warn!("트레이 아이콘 등록 실패 — 작업표시줄 준비 후 재시도");
    } else if announce_autostart {
        tray.info(
            "KakaoAntiAD",
            "카카오톡 광고 차단을 시작했습니다. Windows 시작 시 자동 실행도 켰습니다(작업표시줄 숨겨진 아이콘 메뉴에서 끌 수 있습니다).",
        );
    }

    APP.with(|cell| {
        *cell.borrow_mut() = Some(App {
            rules,
            config,
            tracker,
            tray,
            sessions: BTreeMap::new(),
            exe_cache: HashMap::new(),
            hidden_count: 0,
            last_apply: None,
        })
    });

    // SAFETY: 우리 창에 반복 타이머를 건다.
    unsafe { SetTimer(hwnd, TIMER_TICK, TICK_MS, None) };
    with_app(App::tick);

    // SAFETY: 표준 Win32 메시지 루프.
    unsafe {
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    APP.with(|cell| cell.borrow_mut().take());
    0
}

fn create_window() -> Option<HWND> {
    let class = wide(CLASS_NAME);
    let title = wide("KakaoAntiAD");
    // SAFETY: 클래스 등록과 숨은 최상위 창 생성. 메시지 전용 창은 TaskbarCreated 브로드캐스트를
    // 받지 못하므로, 화면에 보이지 않는 일반 팝업 창을 쓴다.
    unsafe {
        let instance = GetModuleHandleW(null());
        let mut wc: WNDCLASSEXW = zeroed();
        wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
        wc.lpfnWndProc = Some(wndproc);
        wc.hInstance = instance;
        wc.lpszClassName = class.as_ptr();
        if RegisterClassExW(&wc) == 0 {
            return None;
        }
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        (!hwnd.is_null()).then_some(hwnd)
    }
}

fn show_tray_menu(hwnd: HWND, x: i32, y: i32) {
    // 메뉴가 떠 있는 동안에도 타이머가 돌 수 있도록 앱 상태를 빌린 채로 메뉴를 띄우지 않는다.
    let Some(items) = with_app(|app| app.menu()) else { return };
    let Some(cmd) = popup_menu(hwnd, &items, x, y) else { return };
    let quit = with_app(|app| {
        let quit = app.on_command(cmd);
        if quit {
            app.shutdown();
        }
        quit
    });
    if quit == Some(true) {
        // SAFETY: 우리 창.
        unsafe { DestroyWindow(hwnd) };
    }
}

/// 앱 상태를 쓸 수 있을 때 처리하도록 표시하고 짧은 타이머를 건다.
fn defer(hwnd: HWND, flag: &AtomicBool) {
    flag.store(true, Ordering::SeqCst);
    // SAFETY: 우리 창에 타이머를 건다 (같은 ID면 갱신).
    unsafe { SetTimer(hwnd, TIMER_DEFERRED, DEFERRED_MS, None) };
}

/// 앱 상태 없이 되돌린다: 실행 중인 카톡마다 창 모양만 보고 광고 자리·콘텐츠를 원래대로.
fn emergency_restore() {
    let Some(rules) = RULES.get() else { return };
    let mut cache = HashMap::new();
    for pid in snapshot::find_kakao_pids(&rules.main, &mut cache) {
        let snap = snapshot::capture(pid);
        for action in restore_plan(&snap, rules, &RestoreHints::default()) {
            let result = apply::execute(&action, pid);
            info!(pid, ?action, ?result, "세션 종료 중 되돌리기");
        }
    }
}

/// 화면을 되돌리고 종료한다.
fn quit(hwnd: HWND) {
    with_app(App::shutdown);
    // SAFETY: 우리 창. 타이머도 함께 사라진다.
    unsafe { DestroyWindow(hwnd) };
}

fn readd_tray() {
    info!("작업표시줄 재생성 — 트레이 아이콘 재등록");
    with_app(|app| {
        app.tray.readd();
        app.refresh_status();
    });
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => {
            match wparam {
                TIMER_TICK => {
                    with_app(App::tick);
                }
                hook::TIMER_ID => {
                    // SAFETY: 우리 창의 일회성 타이머를 끈다.
                    unsafe { KillTimer(hwnd, hook::TIMER_ID) };
                    hook::clear_pending();
                    with_app(|app| app.process(false));
                }
                TIMER_DEFERRED => {
                    if app_busy() {
                        return 0; // 아직 다른 처리 중: 타이머가 다시 돈다.
                    }
                    // SAFETY: 우리 창의 타이머를 끈다.
                    unsafe { KillTimer(hwnd, TIMER_DEFERRED) };
                    if DEFERRED_READD.swap(false, Ordering::SeqCst) {
                        readd_tray();
                    }
                    if DEFERRED_QUIT.swap(false, Ordering::SeqCst) {
                        quit(hwnd);
                    }
                }
                _ => {}
            }
            0
        }
        WM_TRAY => {
            let event = (lparam as u32) & 0xffff;
            // VERSION_4 협상에 실패했으면 예전 방식(마우스 메시지 그대로)으로 온다.
            let v4 = with_app(|app| app.tray.is_v4()).unwrap_or(true);
            let open = if v4 {
                matches!(event, NIN_SELECT | NIN_KEYSELECT | WM_CONTEXTMENU)
            } else {
                matches!(event, WM_LBUTTONUP | WM_RBUTTONUP)
            };
            if open {
                // WM_CONTEXTMENU의 wParam 좌표는 정의돼 있지 않으므로 커서 위치에 띄운다.
                let mut pt = POINT { x: 0, y: 0 };
                // SAFETY: 출력 구조체에 쓰기만 한다.
                unsafe { GetCursorPos(&mut pt) };
                show_tray_menu(hwnd, pt.x, pt.y);
            }
            0
        }
        // --quit, 작업 끝내기(taskkill), 다시 시작 관리자 등. 모두 화면을 되돌린 뒤 종료한다.
        WM_APP_QUIT | WM_CLOSE => {
            if app_busy() {
                // 다른 처리 중에 중첩되어 들어왔다: 되돌리기를 건너뛰지 않도록 잠시 뒤 처리한다.
                // (바로 다시 게시하면 중첩 루프가 곧장 다시 꺼내 CPU를 계속 쓴다)
                defer(hwnd, &DEFERRED_QUIT);
                return 0;
            }
            quit(hwnd);
            0
        }
        // 로그아웃·종료·다시 시작 관리자: 화면을 되돌리고 완전히 끝낸다.
        // (다시 시작 관리자는 프로세스를 바로 끝내지 않으므로, 타이머가 계속 돌며 다시 적용하지 않게 창을 없앤다)
        WM_ENDSESSION => {
            if wparam != 0 {
                STOPPING.store(true, Ordering::SeqCst);
                if app_busy() {
                    // 이 메시지를 돌려주면 언제든 프로세스가 끝날 수 있으므로 미루지 않는다.
                    // 앱 상태를 빌릴 수 없으니 기록 없이 창 모양만 보고 되돌리고, 종료는 바깥 처리가 끝난 뒤 한다.
                    emergency_restore();
                    defer(hwnd, &DEFERRED_QUIT);
                } else {
                    quit(hwnd);
                }
            }
            0
        }
        WM_APP_ALREADY_RUNNING => {
            with_app(|app| {
                app.tray.info("KakaoAntiAD", "이미 실행 중입니다. 작업표시줄 숨겨진 아이콘에서 확인하세요.")
            });
            0
        }
        WM_DPICHANGED => {
            with_app(|app| app.tray.refresh_icons());
            0
        }
        WM_DESTROY => {
            // SAFETY: 메시지 루프를 끝낸다.
            unsafe { PostQuitMessage(0) };
            0
        }
        m if m != 0 && m == TASKBAR_CREATED.load(Ordering::SeqCst) => {
            if app_busy() {
                defer(hwnd, &DEFERRED_READD);
                return 0;
            }
            readd_tray();
            0
        }
        // SAFETY: 처리하지 않은 메시지는 기본 처리.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
