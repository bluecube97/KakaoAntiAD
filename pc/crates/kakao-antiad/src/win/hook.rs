//! 카톡 창이 나타나거나 움직일 때 알림을 받는 WinEvent 훅.
//!
//! out-of-context 훅이라 카톡 프로세스에 아무것도 주입하지 않는다. 콜백은 우리 스레드의
//! 메시지 루프에서 호출되며, 여기서는 짧은 타이머만 걸고 실제 처리는 타이머에서 한 번에 한다
//! (이벤트가 몰려도 30ms에 한 번만 처리).

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::SetTimer;

pub const TIMER_ID: usize = 2;
const DELAY_MS: u32 = 30;

const EVENT_OBJECT_SHOW: u32 = 0x8002;
const EVENT_OBJECT_HIDE: u32 = 0x8003;
const EVENT_OBJECT_LOCATIONCHANGE: u32 = 0x800B;
const WINEVENT_OUTOFCONTEXT: u32 = 0x0000;
const WINEVENT_SKIPOWNPROCESS: u32 = 0x0002;
const OBJID_WINDOW: i32 = 0;
const CHILDID_SELF: i32 = 0;

static TARGET: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
static PENDING: AtomicBool = AtomicBool::new(false);

/// 이벤트가 오면 타이머를 걸 창.
pub fn set_target(hwnd: HWND) {
    TARGET.store(hwnd, Ordering::SeqCst);
}

/// 처리 타이머가 돌았음을 표시한다 (다음 이벤트가 다시 타이머를 걸 수 있게).
pub fn clear_pending() {
    PENDING.store(false, Ordering::SeqCst);
}

/// 해당 프로세스의 창 표시·숨김·이동 이벤트를 구독한다.
pub fn install(pid: u32) -> Vec<HWINEVENTHOOK> {
    let ranges = [(EVENT_OBJECT_SHOW, EVENT_OBJECT_HIDE), (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE)];
    ranges
        .iter()
        .filter_map(|&(min, max)| {
            // SAFETY: 콜백은 'static 함수이고, out-of-context라 모듈 핸들이 필요 없다.
            let hook = unsafe {
                SetWinEventHook(
                    min,
                    max,
                    null_mut(),
                    Some(on_event),
                    pid,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                )
            };
            (!hook.is_null()).then_some(hook)
        })
        .collect()
}

pub fn uninstall(hooks: &[HWINEVENTHOOK]) {
    for &hook in hooks {
        // SAFETY: install에서 얻은 훅.
        unsafe { UnhookWinEvent(hook) };
    }
}

unsafe extern "system" fn on_event(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    // 캐럿·커서 같은 창 아닌 객체 이벤트는 무시.
    if hwnd.is_null() || id_object != OBJID_WINDOW || id_child != CHILDID_SELF {
        return;
    }
    let target = TARGET.load(Ordering::SeqCst);
    if target.is_null() {
        return;
    }
    if !PENDING.swap(true, Ordering::SeqCst) {
        // SAFETY: target은 우리 스레드가 만든 창.
        unsafe { SetTimer(target, TIMER_ID, DELAY_MS, None) };
    }
}
