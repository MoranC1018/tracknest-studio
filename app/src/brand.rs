//! One approved Takeoff C asset for the native window, toolbar and executable.
//! This only reads our build-time constant. Project data never enters this parser.
const ICON: &[u8] = include_bytes!("../assets/Tracknest.ico");

fn frames() -> impl Iterator<Item = (u32, &'static [u8])> {
    let count = u16::from_le_bytes([ICON[4], ICON[5]]) as usize;
    ICON[6..6 + count * 16]
        .as_chunks::<16>()
        .0
        .iter()
        .map(|entry| {
            let side = if entry[0] == 0 {
                256
            } else {
                u32::from(entry[0])
            };
            let bytes = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
            let pos = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
            (side, &ICON[pos..pos + bytes])
        })
}

pub(crate) fn header_size(dpi: f32) -> u32 {
    let required = (32.0 * dpi).round() as u32;
    frames()
        .map(|(side, _)| side)
        .find(|side| *side >= required)
        .unwrap_or(256)
}

// Coverage from the two approved vector paths at each physical pixel size.
// This is independent of the Windows icon. Tinting happens at paint time.
pub(crate) fn header(size: u32) -> eframe::egui::ColorImage {
    let atlas = image::load_from_memory_with_format(
        include_bytes!("../assets/Tracknest-header.png"),
        image::ImageFormat::Png,
    )
    .expect("Invalid Tracknest mark");
    let y: u32 = frames()
        .map(|(side, _)| side)
        .take_while(|side| *side < size)
        .sum();
    let mask = atlas.crop_imm(0, y, size, size).into_luma8();
    assert_eq!(mask.dimensions(), (size, size));
    eframe::egui::ColorImage {
        size: [size as usize; 2],
        pixels: mask
            .into_raw()
            .into_iter()
            // Both the native glow shader and the evidence renderer multiply
            // tint in gamma space. Keep coverage linear in the stored bytes.
            .map(|a| eframe::egui::Color32::from_rgba_premultiplied(a, a, a, a))
            .collect(),
    }
}
pub(crate) fn header_color(dark: bool) -> eframe::egui::Color32 {
    if dark {
        eframe::egui::Color32::from_rgb(223, 218, 252)
    } else {
        eframe::egui::Color32::from_rgb(24, 23, 39)
    }
}

pub fn window_icon() -> eframe::egui::IconData {
    eframe::egui::IconData {
        rgba: icon(64),
        width: 64,
        height: 64,
    }
}

pub(crate) fn icon(size: u32) -> Vec<u8> {
    let (_, png) = frames()
        .find(|(side, _)| *side == size)
        .expect("Missing Tracknest icon size");
    let rgba = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .expect("Invalid embedded Tracknest artwork")
        .into_rgba8();
    assert_eq!(rgba.dimensions(), (size, size));
    rgba.into_raw()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approved_takeoff_geometry_and_colors_are_present() {
        let rgba = icon(128);
        let pixel = |x: usize, y: usize| &rgba[(y * 128 + x) * 4..][..4];
        let ink = [24u8, 23, 39, 255];
        let tile = [223u8, 218, 252, 255];
        assert_eq!(pixel(0, 0)[3], 0);
        assert_eq!(pixel(64, 15), tile);
        assert_eq!(pixel(78, 65), ink);
        for (x, y) in [(13, 52), (30, 52), (13, 65), (37, 65), (18, 78), (33, 78)] {
            assert_eq!(pixel(x, y), ink);
        }
        for (x, y) in [(35, 52), (13, 78), (38, 78), (30, 58), (32, 72)] {
            assert_eq!(pixel(x, y), tile);
        }
        assert!(rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| (1..255).contains(&p[3])));
    }

    #[test]
    fn transparent_header_keeps_all_three_strokes_at_small_sizes() {
        for (n, _) in frames() {
            let mark = header(n);
            let alpha = |x: u32, y: u32| mark.pixels[(y * n + x) as usize].a();
            assert_eq!(alpha(n / 2, n / 8), 0, "Unexpected tile at {n}");
            assert_eq!(alpha(5 * n / 8, n / 2), 255, "No bird at {n}");
            // Measure inside the common length, away from antialiased end caps.
            // At 16 px the transparent margin is tighter than the normal view box.
            let line: Vec<_> = (0..n)
                .map(|y| (n / 8..=3 * n / 16).any(|x| alpha(x, y) >= 114))
                .collect();
            assert_eq!(
                line.windows(2).filter(|v| !v[0] && v[1]).count(),
                3,
                "Strokes merged at {n}"
            );
            assert!(mark
                .pixels
                .iter()
                .all(|p| p.r() == p.a() && p.g() == p.a() && p.b() == p.a()));
        }
        assert_eq!(header_color(true).to_array(), [223, 218, 252, 255]);
        assert_eq!(header_color(false).to_array(), [24, 23, 39, 255]);
    }

    #[test]
    fn every_icon_frame_is_rgba_and_dpi_aware() {
        let window = window_icon();
        assert_eq!(window.rgba, icon(64));
        assert_eq!((window.width, window.height), (64, 64));
        assert_eq!(&ICON[..4], &[0, 0, 1, 0]);
        let sizes: Vec<_> = frames().map(|(side, _)| side).collect();
        assert_eq!(
            sizes,
            [16, 20, 24, 28, 32, 36, 40, 48, 56, 60, 64, 72, 80, 96, 128, 192, 256]
        );
        for size in sizes {
            let pixels = icon(size);
            assert_eq!(pixels.len(), (size * size * 4) as usize);
            assert_eq!(pixels[3], 0);
            assert!(pixels.as_chunks::<4>().0.contains(&[24, 23, 39, 255]));
            assert!(pixels.as_chunks::<4>().0.contains(&[223, 218, 252, 255]));
        }
        for (scale, size) in [
            (1., 32),
            (1.25, 40),
            (1.5, 48),
            (1.75, 56),
            (2., 64),
            (2.5, 80),
            (3., 96),
        ] {
            assert_eq!(header_size(scale), size);
        }
    }
}
