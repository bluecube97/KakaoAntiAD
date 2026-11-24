//! 계획(Plan)을 실제 창에 적용한다.
//!
//! 모두 비동기 호출(`ShowWindowAsync`, `SWP_ASYNCWINDOWPOS`)을 쓴다.
//! 카톡 UI 스레드가 바쁘거나 멈춰 있어도 우리 쪽이 기다리지 않게 하기 위해서다.

use std::ptr::null_mut;

use antiad_core::detect::Action;
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IsWindow, SET_WINDOW_POS_FLAGS, SW_HIDE, SW_SHOWNA, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOOWNERZORDER, SWP_NOZORDER, SetWindowPos, ShowWindowAsync,
};

use super::snapshot::window_pid;
use super::to_hwnd;

/// 위치는 그대로, 크기만 바꾼다 (부모 좌표가 필요 없음).
const RESIZE_FLAGS: SET_WINDOW_POS_FLAGS =
    SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS;

#[derive(Debug, PartialEq, Eq)]
pub enum Applied {
    Ok,
    /// 그 사이 창이 사라짐 (실패 아님).
    Gone,
    Failed(u32),
}

/// `pid`: 대상 창이 속해 있어야 할 카톡 프로세스. 핸들 값이 그 사이 다른 프로세스의 창에 재사용됐으면
/// 건드리지 않는다 (스냅샷과 조작 사이의 경쟁을 좁힌다).
pub fn execute(action: &Action, pid: u32) -> Applied {
    let h = to_hwnd(action.hwnd());
    // SAFETY: 창이 살아 있고 카톡 소속인지 먼저 확인하고, 비동기 호출만 한다.
    unsafe {
        if IsWindow(h) == 0 || window_pid(h) != pid {
            return Applied::Gone;
        }
        let ok = match *action {
            Action::Hide { .. } => ShowWindowAsync(h, SW_HIDE),
            Action::Show { .. } => ShowWindowAsync(h, SW_SHOWNA),
            Action::Resize { width, height, .. } => SetWindowPos(h, null_mut(), 0, 0, width, height, RESIZE_FLAGS),
        };
        if ok != 0 { Applied::Ok } else { Applied::Failed(GetLastError()) }
    }
}
