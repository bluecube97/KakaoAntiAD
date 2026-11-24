//! 아이콘 미리보기 이미지 생성 (디자인 확인용).
//!
//!   cargo run -p antiad-icon --example preview -- <출력.bmp>
//!
//! 행: 상태 4종 × (밝은 배경, 어두운 배경) / 열: 16·20·24·32px.
//! 각 아이콘을 픽셀 그대로(최근접) 256px로 확대해서 작은 크기의 계단 현상까지 보이게 한다.

use antiad_icon::{IconKind, render};

const SIZES: [u32; 4] = [16, 20, 24, 32];
const CELL: u32 = 256;
const GAP: u32 = 8;
const BACKGROUNDS: [[u8; 3]; 2] = [[243, 243, 243], [32, 32, 32]];

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "icon-preview.bmp".into());
    let cols = SIZES.len() as u32;
    let rows = (IconKind::ALL.len() * BACKGROUNDS.len()) as u32;
    let (w, h) = (cols * (CELL + GAP) + GAP, rows * (CELL + GAP) + GAP);
    let mut rgb = vec![128u8; (w * h * 3) as usize];

    for (ki, kind) in IconKind::ALL.iter().enumerate() {
        for (bi, bg) in BACKGROUNDS.iter().enumerate() {
            let row = (ki * BACKGROUNDS.len() + bi) as u32;
            for (ci, &size) in SIZES.iter().enumerate() {
                let px = render(*kind, size);
                let (ox, oy) = (GAP + ci as u32 * (CELL + GAP), GAP + row * (CELL + GAP));
                for y in 0..CELL {
                    for x in 0..CELL {
                        let (sx, sy) = (x * size / CELL, y * size / CELL);
                        let i = ((sy * size + sx) * 4) as usize;
                        let a = f32::from(px[i + 3]) / 255.0;
                        let o = (((oy + y) * w + ox + x) * 3) as usize;
                        for c in 0..3 {
                            rgb[o + c] = (f32::from(px[i + c]) * a + f32::from(bg[c]) * (1.0 - a)).round() as u8;
                        }
                    }
                }
            }
        }
    }
    std::fs::write(&out, bmp24(w, h, &rgb)).expect("미리보기 저장");
    println!("{out}");
}

fn bmp24(w: u32, h: u32, rgb: &[u8]) -> Vec<u8> {
    let stride = (w * 3).div_ceil(4) * 4;
    let size = 54 + stride * h;
    let mut out = Vec::with_capacity(size as usize);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&[0; 24]);
    for y in (0..h).rev() {
        let mut line = Vec::with_capacity(stride as usize);
        for x in 0..w {
            let i = ((y * w + x) * 3) as usize;
            line.extend_from_slice(&[rgb[i + 2], rgb[i + 1], rgb[i]]);
        }
        line.resize(stride as usize, 0);
        out.extend_from_slice(&line);
    }
    out
}
