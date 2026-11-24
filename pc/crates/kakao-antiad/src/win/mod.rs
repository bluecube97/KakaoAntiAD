//! Win32 공용 도우미.

pub mod apply;
pub mod hook;
pub mod snapshot;

use std::ffi::c_void;
use std::path::Path;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND};
use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// NUL로 끝나는 UTF-16 문자열.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn to_hwnd(v: u64) -> HWND {
    v as usize as *mut c_void
}

pub fn hwnd_value(h: HWND) -> u64 {
    h as usize as u64
}

/// 같은 사용자 세션에서 한 번만 실행되게 하는 이름 있는 뮤텍스.
pub struct SingleInstance(HANDLE);

impl SingleInstance {
    pub fn acquire(name: &str) -> Option<Self> {
        let name = wide(name);
        // SAFETY: 이름은 NUL로 끝나는 UTF-16, 보안 속성은 기본값(null).
        unsafe {
            let handle = CreateMutexW(null_mut(), 0, name.as_ptr());
            if handle.is_null() {
                return None;
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                CloseHandle(handle);
                return None;
            }
            Some(Self(handle))
        }
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        // SAFETY: acquire에서 얻은 유효한 핸들.
        unsafe { CloseHandle(self.0) };
    }
}

/// 매니페스트가 없을 때를 대비한 PerMonitorV2 DPI 선언 (매니페스트가 있으면 실패해도 무방).
pub fn set_dpi_awareness() {
    // SAFETY: 인자 없는 단순 호출.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

/// 명령줄 모드에서 부모 콘솔에 출력하기 위해 붙는다.
pub fn attach_console() {
    // SAFETY: 부모에 콘솔이 없으면 실패할 뿐이다.
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

fn local_time() -> windows_sys::Win32::Foundation::SYSTEMTIME {
    // SAFETY: 출력 구조체에 쓰기만 한다.
    unsafe {
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    }
}

/// `2026-11-24T13:05:09` 형식 현지 시각.
pub fn local_timestamp() -> String {
    let t = local_time();
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

/// 로그용 `2026-11-24 13:05:09.123`.
pub fn local_timestamp_millis() -> String {
    let t = local_time();
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
    )
}

/// 파일 이름용 `20261124-130509`.
pub fn compact_timestamp() -> String {
    let t = local_time();
    format!("{:04}{:02}{:02}-{:02}{:02}{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

/// 프로그램 실행 또는 파일/폴더 열기.
pub fn shell_open(file: &str, params: Option<&str>) {
    let verb = wide("open");
    let file = wide(file);
    let params = params.map(wide);
    // SAFETY: 모든 문자열은 NUL로 끝나는 UTF-16이며 호출 동안 살아 있다.
    unsafe {
        ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            params.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
}

/// 탐색기에서 파일을 선택한 상태로 연다.
pub fn reveal_in_explorer(path: &Path) {
    shell_open("explorer.exe", Some(&format!("/select,\"{}\"", path.display())));
}
