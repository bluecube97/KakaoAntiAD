//! 실행 파일 리소스: 아이콘(코드로 렌더링), 매니페스트(DPI·권한), 버전 정보.

use std::{env, fs, path::PathBuf};

use antiad_icon::{IconKind, ico_file, render};

fn main() {
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let crate_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());

    let images: Vec<(u32, Vec<u8>)> =
        [16u32, 20, 24, 32, 40, 48, 64, 256].iter().map(|&s| (s, render(IconKind::Active, s))).collect();
    let ico = out.join("app.ico");
    fs::write(&ico, ico_file(&images)).unwrap();

    let manifest = crate_dir.join("res").join("app.manifest");
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let mut nums: Vec<u16> = version.split('.').map(|p| p.parse().unwrap_or(0)).collect();
    nums.resize(4, 0);
    let numeric = nums.iter().map(u16::to_string).collect::<Vec<_>>().join(",");
    let rc_path = |p: &PathBuf| p.display().to_string().replace('\\', "/");

    let rc = format!(
        r#"#pragma code_page(65001)
1 ICON "{ico}"
1 24 "{manifest}"
1 VERSIONINFO
FILEVERSION {numeric}
PRODUCTVERSION {numeric}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "041204B0"
    BEGIN
      VALUE "FileDescription", "KakaoAntiAD - 카카오톡 PC 광고 차단"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "kakao-antiad"
      VALUE "OriginalFilename", "kakao-antiad.exe"
      VALUE "ProductName", "KakaoAntiAD"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0412, 1200
  END
END
"#,
        ico = rc_path(&ico),
        manifest = rc_path(&manifest),
    );
    let rc_file = out.join("app.rc");
    fs::write(&rc_file, rc).unwrap();
    embed_resource::compile(&rc_file, embed_resource::NONE).manifest_optional().unwrap();

    println!("cargo:rerun-if-changed=res/app.manifest");
    println!("cargo:rerun-if-changed=build.rs");
}
