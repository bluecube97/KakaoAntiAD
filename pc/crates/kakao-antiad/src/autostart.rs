//! Windows 시작 시 자동 실행 (`HKCU\...\Run`, 관리자 권한 불필요).
//!
//! 작업 관리자 › 시작 앱에서 사용자가 끈 경우는 `StartupApproved\Run` 값으로 판별한다.
//! 이 값은 비공개 형식이라 읽기만 하고 쓰지 않는다 (사용자의 선택을 우회하지 않는다).

use std::ffi::c_void;
use std::path::Path;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};

use crate::win::wide;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const VALUE_NAME: &str = "KakaoAntiAD";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Off,
    On,
    /// 등록은 되어 있지만 작업 관리자에서 꺼짐.
    DisabledByUser,
}

pub fn command_line(exe: &Path) -> String {
    format!("\"{}\" --autostart", exe.display())
}

pub fn state() -> State {
    if read_value(RUN_KEY, RRF_RT_REG_SZ).is_none() {
        return State::Off;
    }
    match read_value(APPROVED_KEY, RRF_RT_REG_BINARY) {
        // 첫 바이트가 홀수(03 등)면 사용 안 함.
        Some(bytes) if bytes.first().is_some_and(|b| b & 1 == 1) => State::DisabledByUser,
        _ => State::On,
    }
}

pub fn registered_command() -> Option<String> {
    read_value(RUN_KEY, RRF_RT_REG_SZ).map(|bytes| {
        let units: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
        String::from_utf16_lossy(&units[..end])
    })
}

pub fn enable(exe: &Path) -> Result<(), u32> {
    let key = wide(RUN_KEY);
    let name = wide(VALUE_NAME);
    let value = wide(&command_line(exe));
    // SAFETY: 모든 문자열은 NUL로 끝나는 UTF-16이며, 길이는 바이트 단위(NUL 포함)로 넘긴다.
    let rc = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            REG_SZ,
            value.as_ptr() as *const c_void,
            (value.len() * 2) as u32,
        )
    };
    if rc == ERROR_SUCCESS { Ok(()) } else { Err(rc) }
}

pub fn disable() -> Result<(), u32> {
    let key = wide(RUN_KEY);
    let name = wide(VALUE_NAME);
    // SAFETY: NUL로 끝나는 UTF-16 문자열.
    let rc = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) };
    if rc == ERROR_SUCCESS || rc == ERROR_FILE_NOT_FOUND { Ok(()) } else { Err(rc) }
}

/// 등록돼 있는데 경로가 현재 exe와 다르면 갱신한다 (파일을 옮겨도 자동 실행 유지).
pub fn sync_path(exe: &Path) -> Result<bool, u32> {
    match registered_command() {
        Some(cmd) if cmd != command_line(exe) => enable(exe).map(|()| true),
        _ => Ok(false),
    }
}

fn read_value(key: &str, flags: u32) -> Option<Vec<u8>> {
    let key = wide(key);
    let name = wide(VALUE_NAME);
    let mut size = 0u32;
    // SAFETY: 먼저 크기를 조회하고, 그 크기의 버퍼로 다시 읽는다.
    unsafe {
        let rc = RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), flags, null_mut(), null_mut(), &mut size);
        if rc != ERROR_SUCCESS {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        let rc = RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            flags,
            null_mut(),
            buf.as_mut_ptr() as *mut c_void,
            &mut size,
        );
        if rc != ERROR_SUCCESS {
            return None;
        }
        buf.truncate(size as usize);
        Some(buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_line_quotes_path() {
        let cmd = command_line(Path::new(r"C:\Users\a b\AppData\Local\Programs\KakaoAntiAD\kakao-antiad.exe"));
        assert_eq!(cmd, r#""C:\Users\a b\AppData\Local\Programs\KakaoAntiAD\kakao-antiad.exe" --autostart"#);
    }
}
