//! 창 트리 스냅샷 모델. 진단 덤프(JSON)와 테스트 픽스처가 이 형식을 쓴다.

use serde::{Deserialize, Serialize};

/// 화면 좌표(물리 픽셀) 사각형.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self { left, top, right, bottom }
    }

    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }

    pub fn is_empty(&self) -> bool {
        self.width() <= 0 || self.height() <= 0
    }

    /// `other`가 이 사각형 안에 완전히 들어가는지.
    pub fn contains(&self, other: &Rect) -> bool {
        other.left >= self.left && other.top >= self.top && other.right <= self.right && other.bottom <= self.bottom
    }

    /// 네 변이 모두 `tol` 픽셀 이내로 같은지.
    pub fn approx_eq(&self, other: &Rect, tol: i32) -> bool {
        (self.left - other.left).abs() <= tol
            && (self.top - other.top).abs() <= tol
            && (self.right - other.right).abs() <= tol
            && (self.bottom - other.bottom).abs() <= tol
    }
}

/// 창 하나와 그 자식들.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WindowNode {
    /// 창 핸들 값. 픽스처에서는 실측 당시 값이 그대로 남는다(식별용).
    pub hwnd: u64,
    pub class: String,
    pub title: String,
    /// 창 자신의 `WS_VISIBLE` 비트 (부모 가시성과 무관).
    pub visible: bool,
    #[serde(default)]
    pub style: u32,
    #[serde(default)]
    pub ex_style: u32,
    /// 창 사각형 (화면 좌표).
    pub rect: Rect,
    /// 클라이언트 영역 (화면 좌표).
    pub client: Rect,
    /// 소유자 창 핸들 (최상위 창만, 없으면 0).
    #[serde(default)]
    pub owner: u64,
    /// 창 DPI (최상위 창만, 모르면 0).
    #[serde(default)]
    pub dpi: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<WindowNode>,
}

impl WindowNode {
    /// 자기 자신을 제외한 모든 하위 창 (깊이 우선).
    pub fn descendants(&self) -> Vec<&WindowNode> {
        let mut out = Vec::new();
        let mut stack: Vec<&WindowNode> = self.children.iter().rev().collect();
        while let Some(node) = stack.pop() {
            out.push(node);
            stack.extend(node.children.iter().rev());
        }
        out
    }

    pub fn is_minimized(&self) -> bool {
        const WS_MINIMIZE: u32 = 0x2000_0000;
        self.style & WS_MINIMIZE != 0
    }
}

/// 한 프로세스의 최상위 창 전체.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProcessSnapshot {
    pub pid: u32,
    #[serde(default)]
    pub exe_version: Option<String>,
    pub windows: Vec<WindowNode>,
}

/// 진단 덤프 파일 형식.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DumpFile {
    pub tool_version: String,
    pub captured_at: String,
    pub processes: Vec<ProcessSnapshot>,
}
