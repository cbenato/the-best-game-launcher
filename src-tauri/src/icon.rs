//! Program icon as an image, for items without a cover.

use std::path::{Path, PathBuf};

const SIZE: i32 = 256;

/// Only programs, shortcuts and Store apps have an icon of their own.
fn has_icon(target: &str) -> bool {
    let lower = target.to_lowercase();
    lower.starts_with(r"shell:appsfolder\") || lower.ends_with(".exe") || lower.ends_with(".lnk")
}

/// Target's icon, stored in `dir` the first time.
pub fn cached(dir: &Path, target: &str) -> Option<PathBuf> {
    if !has_icon(target) {
        return None;
    }
    // FNV-1a: a stable name per target, including across app versions.
    let hash = target.to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    let path = dir.join(format!("{hash:016x}.png"));
    if path.is_file() {
        return Some(path);
    }
    let owned = target.to_string();
    // Own thread: the Shell requires COM.
    let pixels = std::thread::spawn(move || read(&owned)).join().ok()??;
    std::fs::create_dir_all(dir).ok()?;
    std::fs::write(&path, to_png(&pixels)?).ok()?;
    Some(path)
}

fn to_png(rgba: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, SIZE as u32, SIZE as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().ok()?.write_image_data(rgba).ok()?;
    Some(out)
}

/// RGBA pixels of the icon, from top to bottom.
fn read(target: &str) -> Option<Vec<u8>> {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::SIZE as Dimensions;
    use windows::Win32::Graphics::Gdi::{
        DeleteObject, GetDC, GetDIBits, ReleaseDC, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS,
    };
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY};

    let mut pixels = vec![0u8; (SIZE * SIZE * 4) as usize];
    // SAFETY: the COM objects are released before CoUninitialize, and the buffer has the size requested from GetDIBits.
    let lines = unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let bitmap = SHCreateItemFromParsingName::<_, _, IShellItemImageFactory>(&HSTRING::from(target), None)
            .and_then(|item| item.GetImage(Dimensions { cx: SIZE, cy: SIZE }, SIIGBF_ICONONLY));
        let lines = bitmap.map_or(0, |bitmap| {
            let mut info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: SIZE,
                    biHeight: -SIZE,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let dc = GetDC(None);
            let lines =
                GetDIBits(dc, bitmap, 0, SIZE as u32, Some(pixels.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
            ReleaseDC(None, dc);
            let _ = DeleteObject(bitmap.into());
            lines
        });
        if com.is_ok() {
            CoUninitialize();
        }
        lines
    };
    if lines != SIZE || pixels.chunks_exact(4).all(|p| p[3] == 0) {
        return None;
    }
    // Windows delivers BGRA with the color already multiplied by the transparency.
    for p in pixels.chunks_exact_mut(4) {
        p.swap(0, 2);
        let alpha = p[3] as u32;
        if alpha > 0 {
            for c in &mut p[..3] {
                *c = (*c as u32 * 255 / alpha).min(255) as u8;
            }
        }
    }
    Some(pixels)
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_program_icon_once() {
        let dir = std::env::temp_dir().join(format!("clauncher-icon-{}", std::process::id()));
        let exe = format!(r"{}\explorer.exe", std::env::var("WINDIR").unwrap());
        let path = super::cached(&dir, &exe).unwrap();
        assert!(std::fs::read(&path).unwrap().starts_with(b"\x89PNG"));
        assert_eq!(super::cached(&dir, &exe), Some(path));
        assert_eq!(super::cached(&dir, "https://example.com"), None);
        std::fs::remove_dir_all(dir).ok();
    }
}
