//! Lecture des SVG (et SVGZ) : rendus en image par craft-svg (usvg + resvg),
//! avec les polices du système pour les textes.

use craft_svg::tree::{self, draw, usvg};
use image::RgbaImage;
use std::path::Path;

/// Côté le plus long de l'image rendue, en pixels (comme les PDF).
const LONG_SIDE_PX: f32 = 3000.0;

pub fn is_svg(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg") || e.eq_ignore_ascii_case("svgz"))
}

pub fn render(path: &Path) -> Result<RgbaImage, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    // usvg descend en récursion : fil avec une grande pile (voir craft-svg).
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(move || render_bytes(&bytes))
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "rendu SVG interrompu".to_string())?
}

fn render_bytes(bytes: &[u8]) -> Result<RgbaImage, String> {
    let limits = tree::Limits::default();
    let mut opt = usvg::Options { image_href_resolver: tree::image_resolver(limits), ..Default::default() };
    opt.fontdb_mut().load_system_fonts();
    let t = tree::parse(bytes, &limits, &opt).map_err(|e| e.to_string())?;
    let (w, h) = (t.size().width(), t.size().height());
    if !(w > 0.0 && h > 0.0) {
        return Err("SVG sans taille".into());
    }
    let k = LONG_SIDE_PX / w.max(h);
    let (pw, ph) = (((w * k).round() as u32).max(1), ((h * k).round() as u32).max(1));
    let pm = draw::render(&t, usvg::Transform::from_scale(k, k), pw, ph, 0, 2 << 30).map_err(|r| r.message)?;
    // Pixels prémultipliés → RVBA classique.
    let mut img = RgbaImage::new(pw, ph);
    for (dst, src) in img.pixels_mut().zip(pm.pixels()) {
        let c = src.demultiply();
        *dst = image::Rgba([c.red(), c.green(), c.blue(), c.alpha()]);
    }
    Ok(img)
}

#[cfg(test)]
mod tests {
    #[test]
    fn renders_a_simple_svg() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="75mm" height="55mm" viewBox="0 0 75 55">
            <rect width="75" height="55" fill="#1e90ff"/><circle cx="37.5" cy="27.5" r="20" fill="#ff8800"/></svg>"##;
        let img = super::render_bytes(svg).unwrap();
        assert_eq!(img.width(), 3000);
        assert_eq!(img.height(), 2200);
        assert_eq!(img.get_pixel(5, 5).0, [0x1e, 0x90, 0xff, 255]);
        assert_eq!(img.get_pixel(1500, 1100).0, [0xff, 0x88, 0x00, 255]);
    }
}
