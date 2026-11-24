//! 실행 파일과 같은 앱 아이콘(.ico)을 파일로 저장한다 (MSI의 "앱 및 기능"·시작 메뉴 아이콘용).
//!
//!   cargo run -p antiad-icon --example ico -- <출력.ico>

use antiad_icon::{IconKind, ico_file, render};

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "app.ico".into());
    let images: Vec<(u32, Vec<u8>)> =
        [16u32, 20, 24, 32, 40, 48, 64, 256].iter().map(|&s| (s, render(IconKind::Active, s))).collect();
    std::fs::write(&out, ico_file(&images)).expect("아이콘 저장");
    println!("{out}");
}
