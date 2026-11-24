//! 아이콘을 코드로 그린다. 외부 이미지 파일 없이, 필요한 크기(DPI)에 맞춰 바로 렌더링한다.
//!
//! 모양: 말풍선(채팅) + 상태 기호. 색과 기호로 상태를 구분한다.
//! - 차단 중: 초록 + 체크
//! - 대기: 회색 + 점 세 개
//! - 일시정지: 진회색 + 일시정지 막대
//! - 확인 필요: 노랑 + 느낌표
//!
//! 외곽선을 둘러서 밝은·어두운 작업표시줄 모두에서 윤곽이 보이게 한다.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IconKind {
    Active,
    Waiting,
    Paused,
    Warning,
}

impl IconKind {
    pub const ALL: [IconKind; 4] = [IconKind::Active, IconKind::Waiting, IconKind::Paused, IconKind::Warning];
}

struct Palette {
    fill: [u8; 3],
    outline: [u8; 3],
    glyph: [u8; 3],
}

fn palette(kind: IconKind) -> Palette {
    match kind {
        IconKind::Active => Palette { fill: [34, 165, 89], outline: [14, 92, 46], glyph: [255, 255, 255] },
        IconKind::Waiting => Palette { fill: [154, 160, 166], outline: [74, 79, 85], glyph: [255, 255, 255] },
        IconKind::Paused => Palette { fill: [110, 115, 122], outline: [52, 56, 61], glyph: [255, 255, 255] },
        IconKind::Warning => Palette { fill: [245, 180, 0], outline: [138, 97, 0], glyph: [31, 31, 31] },
    }
}

/// `size`×`size` RGBA 픽셀 (straight alpha, 위→아래 행 순서).
pub fn render(kind: IconKind, size: u32) -> Vec<u8> {
    const SS: u32 = 4; // 4×4 슈퍼샘플링 안티에일리어싱
    let n = size as f32;
    let outline = (n / 16.0).max(1.0) / n;
    let pal = palette(kind);
    let mut out = vec![0u8; (size * size * 4) as usize];

    for py in 0..size {
        for px in 0..size {
            let mut acc = [0f32; 3];
            let mut covered = 0u32;
            for sy in 0..SS {
                for sx in 0..SS {
                    let x = (px as f32 + (sx as f32 + 0.5) / SS as f32) / n;
                    let y = (py as f32 + (sy as f32 + 0.5) / SS as f32) / n;
                    let d = bubble(x, y);
                    if d > 0.0 {
                        continue;
                    }
                    let c = if glyph(kind, x, y) {
                        pal.glyph
                    } else if d < -outline {
                        pal.fill
                    } else {
                        pal.outline
                    };
                    for i in 0..3 {
                        acc[i] += f32::from(c[i]);
                    }
                    covered += 1;
                }
            }
            if covered > 0 {
                let i = ((py * size + px) * 4) as usize;
                for ch in 0..3 {
                    out[i + ch] = (acc[ch] / covered as f32).round() as u8;
                }
                out[i + 3] = (covered as f32 / (SS * SS) as f32 * 255.0).round() as u8;
            }
        }
    }
    out
}

/// 말풍선 몸통(둥근 사각형) + 꼬리(삼각형)의 부호 거리. 음수면 안쪽.
fn bubble(x: f32, y: f32) -> f32 {
    let body = round_rect(x, y, 0.5, 0.43, 0.45, 0.36, 0.24);
    let tail = triangle(x, y, (0.20, 0.70), (0.44, 0.74), (0.14, 0.95));
    body.min(tail)
}

fn glyph(kind: IconKind, x: f32, y: f32) -> bool {
    match kind {
        IconKind::Active => segment(x, y, 0.30, 0.44, 0.44, 0.57).min(segment(x, y, 0.44, 0.57, 0.70, 0.29)) < 0.055,
        IconKind::Waiting => [0.30, 0.50, 0.70].iter().any(|&cx| dist(x, y, cx, 0.43) < 0.065),
        IconKind::Paused => segment(x, y, 0.41, 0.28, 0.41, 0.58).min(segment(x, y, 0.59, 0.28, 0.59, 0.58)) < 0.06,
        IconKind::Warning => segment(x, y, 0.5, 0.24, 0.5, 0.48) < 0.06 || dist(x, y, 0.5, 0.62) < 0.065,
    }
}

fn dist(x: f32, y: f32, cx: f32, cy: f32) -> f32 {
    ((x - cx).powi(2) + (y - cy).powi(2)).sqrt()
}

fn round_rect(x: f32, y: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let qx = (x - cx).abs() - (hw - r);
    let qy = (y - cy).abs() - (hh - r);
    let (ox, oy) = (qx.max(0.0), qy.max(0.0));
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

/// 점과 선분 사이 거리.
fn segment(x: f32, y: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let (pax, pay) = (x - ax, y - ay);
    let (bax, bay) = (bx - ax, by - ay);
    let h = ((pax * bax + pay * bay) / (bax * bax + bay * bay)).clamp(0.0, 1.0);
    ((pax - bax * h).powi(2) + (pay - bay * h).powi(2)).sqrt()
}

/// 삼각형 부호 거리 (Inigo Quilez 공식).
fn triangle(x: f32, y: f32, p0: (f32, f32), p1: (f32, f32), p2: (f32, f32)) -> f32 {
    let e = [(p1.0 - p0.0, p1.1 - p0.1), (p2.0 - p1.0, p2.1 - p1.1), (p0.0 - p2.0, p0.1 - p2.1)];
    let v = [(x - p0.0, y - p0.1), (x - p1.0, y - p1.1), (x - p2.0, y - p2.1)];
    let s = (e[0].0 * e[2].1 - e[0].1 * e[2].0).signum();
    let mut dmin = f32::MAX;
    let mut smin = f32::MAX;
    for i in 0..3 {
        let (ex, ey) = e[i];
        let (vx, vy) = v[i];
        let h = ((vx * ex + vy * ey) / (ex * ex + ey * ey)).clamp(0.0, 1.0);
        let (qx, qy) = (vx - ex * h, vy - ey * h);
        dmin = dmin.min(qx * qx + qy * qy);
        smin = smin.min(s * (vx * ey - vy * ex));
    }
    -dmin.sqrt() * smin.signum()
}

/// 아이콘 리소스 이미지 한 장: BITMAPINFOHEADER + BGRA(아래→위) + AND 마스크.
/// `.ico` 항목이자 `CreateIconFromResourceEx`의 입력 형식이다.
pub fn bmp_image(size: u32, rgba: &[u8]) -> Vec<u8> {
    assert_eq!(rgba.len(), (size * size * 4) as usize);
    let mask_stride = size.div_ceil(32) * 4;
    let xor_len = size * size * 4;
    let and_len = mask_stride * size;

    let mut out = Vec::with_capacity((40 + xor_len + and_len) as usize);
    out.extend_from_slice(&40u32.to_le_bytes()); // biSize
    out.extend_from_slice(&(size as i32).to_le_bytes()); // biWidth
    out.extend_from_slice(&(size as i32 * 2).to_le_bytes()); // biHeight (XOR + AND)
    out.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    out.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    out.extend_from_slice(&0u32.to_le_bytes()); // biCompression = BI_RGB
    out.extend_from_slice(&(xor_len + and_len).to_le_bytes()); // biSizeImage
    out.extend_from_slice(&[0u8; 16]); // 해상도, 팔레트 (미사용)

    for row in (0..size).rev() {
        for col in 0..size {
            let i = ((row * size + col) * 4) as usize;
            out.extend_from_slice(&[rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]]);
        }
    }
    for row in (0..size).rev() {
        let mut line = vec![0u8; mask_stride as usize];
        for col in 0..size {
            if rgba[((row * size + col) * 4 + 3) as usize] == 0 {
                line[(col / 8) as usize] |= 0x80 >> (col % 8);
            }
        }
        out.extend_from_slice(&line);
    }
    out
}

/// 여러 크기의 이미지를 담은 `.ico` 파일. `images`는 (크기, RGBA).
pub fn ico_file(images: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let bodies: Vec<Vec<u8>> = images.iter().map(|(s, px)| bmp_image(*s, px)).collect();
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // type = icon
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len() as u32;
    for ((size, _), body) in images.iter().zip(&bodies) {
        let dim = if *size >= 256 { 0u8 } else { *size as u8 };
        out.extend_from_slice(&[dim, dim, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes()); // planes
        out.extend_from_slice(&32u16.to_le_bytes()); // bit count
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += body.len() as u32;
    }
    for body in bodies {
        out.extend_from_slice(&body);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alpha(px: &[u8], size: u32, x: u32, y: u32) -> u8 {
        px[((y * size + x) * 4 + 3) as usize]
    }

    #[test]
    fn renders_opaque_center_and_transparent_corner() {
        for kind in IconKind::ALL {
            for size in [16, 20, 24, 32, 48, 256] {
                let px = render(kind, size);
                assert_eq!(px.len(), (size * size * 4) as usize);
                assert_eq!(alpha(&px, size, size / 2, size * 2 / 5), 255, "{kind:?} {size}");
                assert_eq!(alpha(&px, size, 0, 0), 0, "{kind:?} {size}");
                assert_eq!(alpha(&px, size, size - 1, size - 1), 0, "{kind:?} {size}");
            }
        }
    }

    #[test]
    fn states_are_visually_distinct() {
        let imgs: Vec<Vec<u8>> = IconKind::ALL.iter().map(|k| render(*k, 32)).collect();
        for i in 0..imgs.len() {
            for j in i + 1..imgs.len() {
                assert_ne!(imgs[i], imgs[j]);
            }
        }
    }

    #[test]
    fn ico_layout_is_valid() {
        let imgs: Vec<(u32, Vec<u8>)> = [16u32, 256].iter().map(|&s| (s, render(IconKind::Active, s))).collect();
        let ico = ico_file(&imgs);
        assert_eq!(&ico[0..6], &[0, 0, 1, 0, 2, 0]);
        assert_eq!(ico[6], 16);
        assert_eq!(ico[22], 0, "256은 0으로 기록");
        let first_offset = u32::from_le_bytes(ico[18..22].try_into().unwrap()) as usize;
        assert_eq!(first_offset, 6 + 32);
        assert_eq!(u32::from_le_bytes(ico[first_offset..first_offset + 4].try_into().unwrap()), 40);
        let len16 = 40 + 16 * 16 * 4 + 4 * 16;
        assert_eq!(u32::from_le_bytes(ico[14..18].try_into().unwrap()) as usize, len16);
    }
}
