//! 카카오톡 프로세스의 창 트리를 [`ProcessSnapshot`]으로 수집한다.
//!
//! 다른 프로세스 창에 대한 `GetWindowTextW`는 메시지를 보내지 않고 저장된 제목을 바로 읽으므로,
//! 카톡이 응답 없음 상태여도 이 수집이 멈추지 않는다.

use std::collections::{BTreeSet, HashMap};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;

use antiad_core::model::{ProcessSnapshot, Rect, WindowNode};
use antiad_core::rules::MainRule;
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_CHILD, GW_HWNDNEXT, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetClientRect, GetWindow,
    GetWindowLongPtrW, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, WS_VISIBLE,
};

use super::{hwnd_value, wide};

const MAX_DEPTH: u32 = 16;
const MAX_NODES: usize = 4000;

/// 모든 최상위 창.
pub fn top_levels() -> Vec<HWND> {
    unsafe extern "system" fn collect(h: HWND, lp: LPARAM) -> i32 {
        // SAFETY: lp는 아래에서 넘긴 Vec<HWND>의 포인터이고 EnumWindows 동안 유효하다.
        let out = unsafe { &mut *(lp as *mut Vec<HWND>) };
        out.push(h);
        1
    }
    let mut out: Vec<HWND> = Vec::with_capacity(512);
    // SAFETY: 콜백은 동기적으로만 호출되며 out은 그동안 살아 있다.
    unsafe { EnumWindows(Some(collect), &mut out as *mut Vec<HWND> as LPARAM) };
    out
}

pub fn window_pid(h: HWND) -> u32 {
    let mut pid = 0u32;
    // SAFETY: 잘못된 핸들이면 0을 돌려줄 뿐이다.
    unsafe { GetWindowThreadProcessId(h, &mut pid) };
    pid
}

pub fn class_name(h: HWND) -> String {
    let mut buf = [0u16; 256];
    // SAFETY: 버퍼 길이를 정확히 넘긴다.
    let n = unsafe { GetClassNameW(h, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

pub fn title(h: HWND) -> String {
    let mut buf = [0u16; 512];
    // SAFETY: 버퍼 길이를 정확히 넘긴다.
    let n = unsafe { GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn rect_of(r: RECT) -> Rect {
    Rect::new(r.left, r.top, r.right, r.bottom)
}

fn window_rect(h: HWND) -> Rect {
    let mut r: RECT = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: 출력 구조체에 쓰기만 한다.
    unsafe { GetWindowRect(h, &mut r) };
    rect_of(r)
}

/// 클라이언트 영역을 화면 좌표로.
fn client_rect(h: HWND) -> Rect {
    let mut r: RECT = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let mut origin = POINT { x: 0, y: 0 };
    // SAFETY: 출력 구조체에 쓰기만 한다.
    unsafe {
        GetClientRect(h, &mut r);
        ClientToScreen(h, &mut origin);
    }
    Rect::new(origin.x, origin.y, origin.x + r.right, origin.y + r.bottom)
}

fn node(h: HWND, top: bool, depth: u32, budget: &mut usize) -> WindowNode {
    *budget = budget.saturating_sub(1);
    let mut children = Vec::new();
    if depth < MAX_DEPTH {
        // SAFETY: 직계 자식을 Z 순서대로 따라간다. 도중에 창이 사라지면 null이 돌아와 끝난다.
        let mut child = unsafe { GetWindow(h, GW_CHILD) };
        while !child.is_null() && *budget > 0 {
            children.push(node(child, false, depth + 1, budget));
            child = unsafe { GetWindow(child, GW_HWNDNEXT) };
        }
    }
    // SAFETY: 잘못된 핸들이면 0을 돌려줄 뿐이다.
    let (style, ex_style, owner, dpi) = unsafe {
        let style = GetWindowLongPtrW(h, GWL_STYLE) as u32;
        let ex_style = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let (owner, dpi) = if top { (hwnd_value(GetWindow(h, GW_OWNER)), GetDpiForWindow(h)) } else { (0, 0) };
        (style, ex_style, owner, dpi)
    };
    WindowNode {
        hwnd: hwnd_value(h),
        class: class_name(h),
        title: title(h),
        visible: style & WS_VISIBLE != 0,
        style,
        ex_style,
        rect: window_rect(h),
        client: client_rect(h),
        owner,
        dpi,
        children,
    }
}

/// 한 프로세스의 최상위 창 전체와 그 하위 트리.
pub fn capture(pid: u32) -> ProcessSnapshot {
    let mut budget = MAX_NODES;
    let windows =
        top_levels().into_iter().filter(|&h| window_pid(h) == pid).map(|h| node(h, true, 0, &mut budget)).collect();
    ProcessSnapshot { pid, exe_version: None, windows }
}

/// 메인 창 후보 클래스를 가진 최상위 창의 프로세스 중 카카오톡인 것.
/// `cache`는 pid별 판정 결과 (실행 파일 경로 조회를 매번 하지 않으려고).
pub fn find_kakao_pids(rule: &MainRule, cache: &mut HashMap<u32, bool>) -> Vec<u32> {
    let candidates: BTreeSet<u32> = top_levels()
        .into_iter()
        .filter(|&h| rule.classes.iter().any(|c| *c == class_name(h)))
        .map(window_pid)
        .filter(|&pid| pid != 0)
        .collect();
    cache.retain(|pid, _| candidates.contains(pid));
    candidates
        .into_iter()
        .filter(|&pid| {
            *cache.entry(pid).or_insert_with(|| {
                process_exe_path(pid)
                    .and_then(|p| p.file_name().map(|n| n.to_string_lossy().eq_ignore_ascii_case(&rule.process)))
                    .unwrap_or(false)
            })
        })
        .collect()
}

pub fn process_exe_path(pid: u32) -> Option<PathBuf> {
    // SAFETY: 조회 권한만 요청하고, 핸들은 반드시 닫는다.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len);
        CloseHandle(process);
        (ok != 0).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
    }
}

/// 실행 파일의 파일 버전 (예: `26.10.0.5364`).
pub fn file_version(path: &Path) -> Option<String> {
    let wpath = wide(&path.to_string_lossy());
    // SAFETY: 버퍼 크기를 먼저 조회한 뒤 그 크기로 할당하고, VerQueryValueW 결과는 버퍼 안을 가리킨다.
    unsafe {
        let size = GetFileVersionInfoSizeW(wpath.as_ptr(), null_mut());
        if size == 0 {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        if GetFileVersionInfoW(wpath.as_ptr(), 0, size, buf.as_mut_ptr() as *mut c_void) == 0 {
            return None;
        }
        let root = wide("\\");
        let mut info: *mut c_void = null_mut();
        let mut len = 0u32;
        if VerQueryValueW(buf.as_ptr() as *const c_void, root.as_ptr(), &mut info, &mut len) == 0 || info.is_null() {
            return None;
        }
        let info = &*(info as *const VS_FIXEDFILEINFO);
        Some(format!(
            "{}.{}.{}.{}",
            info.dwFileVersionMS >> 16,
            info.dwFileVersionMS & 0xffff,
            info.dwFileVersionLS >> 16,
            info.dwFileVersionLS & 0xffff
        ))
    }
}
