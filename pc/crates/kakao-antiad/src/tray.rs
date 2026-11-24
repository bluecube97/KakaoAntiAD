//! 작업표시줄 알림 영역(숨겨진 아이콘) 아이콘·툴팁·메뉴·알림.

use std::mem::{size_of, zeroed};
use std::ptr::null;

use antiad_icon::{IconKind, bmp_image, render};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_INFO, NIIF_WARNING, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NIM_SETVERSION, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconFromResourceEx, CreatePopupMenu, DestroyIcon, DestroyMenu, HICON, LR_DEFAULTCOLOR,
    MF_CHECKED, MF_GRAYED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, PostMessageW, SM_CXSMICON, SetForegroundWindow,
    TPM_BOTTOMALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTALIGN, TPM_RIGHTBUTTON, TrackPopupMenu, WM_NULL,
};

use crate::win::wide;

/// 트레이 아이콘이 보내는 콜백 메시지.
pub const WM_TRAY: u32 = windows_sys::Win32::UI::WindowsAndMessaging::WM_APP + 1;
const TRAY_ID: u32 = 1;

pub struct Tray {
    hwnd: HWND,
    icons: Vec<(IconKind, HICON)>,
    kind: IconKind,
    tip: String,
    added: bool,
    /// NOTIFYICON_VERSION_4 협상 성공 여부 (실패하면 예전 방식 이벤트가 온다).
    v4: bool,
}

impl Tray {
    pub fn new(hwnd: HWND, kind: IconKind, tip: &str) -> Self {
        Self { hwnd, icons: render_icons(hwnd), kind, tip: tip.into(), added: false, v4: false }
    }

    fn icon(&self, kind: IconKind) -> HICON {
        self.icons.iter().find(|(k, _)| *k == kind).map_or(std::ptr::null_mut(), |(_, h)| *h)
    }

    fn base(&self) -> NOTIFYICONDATAW {
        // SAFETY: NOTIFYICONDATAW는 0으로 채워도 유효한 POD 구조체다.
        let mut data: NOTIFYICONDATAW = unsafe { zeroed() };
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = self.hwnd;
        data.uID = TRAY_ID;
        data
    }

    /// 아이콘·툴팁·콜백을 모두 채운 구조체.
    fn full(&self) -> NOTIFYICONDATAW {
        let mut data = self.base();
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
        data.uCallbackMessage = WM_TRAY;
        data.hIcon = self.icon(self.kind);
        copy_wstr(&mut data.szTip, &self.tip);
        data
    }

    pub fn add(&mut self) -> bool {
        let data = self.full();
        // SAFETY: 완전히 초기화된 구조체의 포인터.
        let mut ok = unsafe { Shell_NotifyIconW(NIM_ADD, &data) } != 0;
        if !ok {
            // 이미 등록돼 있거나, 로그인 직후 셸이 실제로는 추가해 놓고 시간 초과를 돌려준 경우:
            // 추가 대신 수정으로 시도한다 (그렇지 않으면 아이콘이 갱신되지 않은 채 굳는다).
            ok = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) } != 0;
        }
        self.added = ok;
        if ok {
            self.negotiate_version();
        }
        ok
    }

    fn negotiate_version(&mut self) {
        let mut data = self.base();
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        // SAFETY: 완전히 초기화된 구조체의 포인터.
        self.v4 = unsafe { Shell_NotifyIconW(NIM_SETVERSION, &data) } != 0;
    }

    pub fn is_v4(&self) -> bool {
        self.v4
    }

    /// 탐색기 재시작(TaskbarCreated) 후 다시 등록한다.
    pub fn readd(&mut self) -> bool {
        self.replace_icons();
        let data = self.base();
        // SAFETY: 남아 있을지 모르는 이전 등록을 지운다 (없으면 실패할 뿐).
        unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
        self.added = false;
        self.add()
    }

    /// 배율(DPI) 변경 후 새 크기로 아이콘만 다시 그린다.
    pub fn refresh_icons(&mut self) {
        self.replace_icons();
        if !self.added {
            self.add();
            return;
        }
        let mut data = self.base();
        data.uFlags = NIF_ICON;
        data.hIcon = self.icon(self.kind);
        // SAFETY: 완전히 초기화된 구조체의 포인터.
        if unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) } == 0 {
            self.added = false;
        }
    }

    fn replace_icons(&mut self) {
        self.destroy_icons();
        self.icons = render_icons(self.hwnd);
    }

    /// 아이콘·툴팁이 바뀐 경우에만 갱신한다. 실패하면 다음 갱신 때 다시 등록을 시도한다.
    pub fn set(&mut self, kind: IconKind, tip: &str) {
        if self.added && !self.v4 {
            self.negotiate_version();
        }
        if kind == self.kind && tip == self.tip && self.added {
            return;
        }
        self.kind = kind;
        self.tip = tip.into();
        if !self.added {
            self.add();
            return;
        }
        let data = self.full();
        // SAFETY: 완전히 초기화된 구조체의 포인터.
        if unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) } == 0 {
            self.added = false;
        }
    }

    /// Windows 알림(토스트)을 띄운다. 툴팁 표시 설정(NIF_SHOWTIP)이 풀리지 않게 함께 보낸다.
    pub fn balloon(&self, title: &str, body: &str) {
        self.notify(title, body, true);
    }

    /// 안내용 알림 (경고 아이콘 없이).
    pub fn info(&self, title: &str, body: &str) {
        self.notify(title, body, false);
    }

    fn notify(&self, title: &str, body: &str, warning: bool) {
        let mut data = self.base();
        data.uFlags = NIF_INFO | NIF_TIP | NIF_SHOWTIP;
        data.dwInfoFlags = if warning { NIIF_WARNING } else { NIIF_INFO };
        copy_wstr(&mut data.szTip, &self.tip);
        copy_wstr(&mut data.szInfoTitle, title);
        copy_wstr(&mut data.szInfo, body);
        // SAFETY: 완전히 초기화된 구조체의 포인터.
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
    }

    pub fn remove(&mut self) {
        if self.added {
            let data = self.base();
            // SAFETY: 완전히 초기화된 구조체의 포인터.
            unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
            self.added = false;
        }
    }

    fn destroy_icons(&mut self) {
        for (_, h) in self.icons.drain(..) {
            if !h.is_null() {
                // SAFETY: render_icons에서 만든 아이콘.
                unsafe { DestroyIcon(h) };
            }
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.remove();
        self.destroy_icons();
    }
}

/// 현재 DPI의 작은 아이콘 크기로 상태별 아이콘을 그린다.
/// PerMonitorV2 프로세스에서 `GetSystemMetrics`는 로그인 시점 DPI를 돌려주므로 DPI를 명시한다.
fn render_icons(hwnd: HWND) -> Vec<(IconKind, HICON)> {
    // SAFETY: 단순 조회.
    let size = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForWindow(hwnd).max(96)) }.clamp(16, 256) as u32;
    IconKind::ALL
        .iter()
        .map(|&kind| {
            let image = bmp_image(size, &render(kind, size));
            // SAFETY: image는 올바른 아이콘 리소스 형식(BITMAPINFOHEADER + XOR + AND)이다.
            let icon = unsafe {
                CreateIconFromResourceEx(
                    image.as_ptr(),
                    image.len() as u32,
                    1,
                    0x0003_0000,
                    size as i32,
                    size as i32,
                    LR_DEFAULTCOLOR,
                )
            };
            (kind, icon)
        })
        .collect()
}

/// 고정 길이 UTF-16 버퍼에 복사 (넘치면 자르고 NUL로 끝낸다).
fn copy_wstr(dst: &mut [u16], s: &str) {
    let max = dst.len() - 1;
    let mut n = 0;
    for unit in s.encode_utf16().take(max) {
        dst[n] = unit;
        n += 1;
    }
    // 서로게이트 쌍이 잘렸으면 앞쪽 반도 버린다.
    if n > 0 && (0xD800..0xDC00).contains(&dst[n - 1]) {
        n -= 1;
    }
    dst[n] = 0;
}

pub enum MenuItem {
    Label(String),
    Check { id: u32, text: String, checked: bool },
    Item { id: u32, text: String },
    Separator,
}

/// 팝업 메뉴를 띄우고 선택한 명령 ID를 돌려준다 (취소하면 None).
pub fn popup_menu(hwnd: HWND, items: &[MenuItem], x: i32, y: i32) -> Option<u32> {
    // SAFETY: 메뉴는 이 함수 안에서 만들고 없앤다. 문자열은 호출 동안 살아 있다.
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return None;
        }
        for item in items {
            match item {
                MenuItem::Label(text) => {
                    let t = wide(text);
                    AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, t.as_ptr());
                }
                MenuItem::Check { id, text, checked } => {
                    let t = wide(text);
                    let flag = if *checked { MF_CHECKED } else { MF_UNCHECKED };
                    AppendMenuW(menu, MF_STRING | flag, *id as usize, t.as_ptr());
                }
                MenuItem::Item { id, text } => {
                    let t = wide(text);
                    AppendMenuW(menu, MF_STRING, *id as usize, t.as_ptr());
                }
                MenuItem::Separator => {
                    AppendMenuW(menu, MF_SEPARATOR, 0, null());
                }
            }
        }
        // 메뉴 밖을 클릭하면 닫히도록 하는 Win32 관례.
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_RIGHTALIGN | TPM_BOTTOMALIGN,
            x,
            y,
            0,
            hwnd,
            null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        (cmd > 0).then_some(cmd as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::copy_wstr;

    #[test]
    fn copy_truncates_and_terminates() {
        let mut buf = [0xFFFFu16; 4];
        copy_wstr(&mut buf, "abcdef");
        assert_eq!(buf, [b'a' as u16, b'b' as u16, b'c' as u16, 0]);
    }

    #[test]
    fn copy_does_not_split_surrogate_pair() {
        let mut buf = [0xFFFFu16; 3];
        copy_wstr(&mut buf, "a😀");
        assert_eq!(buf[..2], [b'a' as u16, 0]);
    }
}
