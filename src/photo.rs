//! Lecture des images (PNG, JPEG…) : orientation notée par l'appareil photo et profil ICC intégré.

use crate::icc::Profile;
use image::{DynamicImage, ImageDecoder, ImageReader, RgbaImage};
use std::path::Path;

/// Image et profil ICC qu'elle contient. `upright` : la remettre droite, car un téléphone
/// enregistre souvent la photo couchée, avec une note pour la tourner.
pub fn load(path: &Path, upright: bool) -> Result<(RgbaImage, Option<Profile>), String> {
    let mut decoder = ImageReader::open(path)
        .and_then(|r| r.with_guessed_format())
        .map_err(|e| e.to_string())?
        .into_decoder()
        .map_err(|e| e.to_string())?;
    // Un profil ou une note illisible n'empêche pas d'ouvrir l'image.
    let profile = decoder.icc_profile().ok().flatten().and_then(Profile::embedded);
    let orientation = decoder.orientation().ok();
    let mut img = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    if let Some(o) = orientation.filter(|_| upright) {
        img.apply_orientation(o);
    }
    Ok((img.to_rgba8(), profile))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icc::Color;
    use image::{ExtendedColorType, ImageEncoder, codecs::jpeg::JpegEncoder};
    use lcms2::{CIExyY, CIExyYTRIPLE, Profile as LProfile, ToneCurve};

    /// Rouge à gauche, bleu à droite, en 60 × 40.
    fn two_colors(exif: Option<u8>, icc: Option<Vec<u8>>, name: &str) -> std::path::PathBuf {
        let img = image::RgbImage::from_fn(60, 40, |x, _| image::Rgb(if x < 30 { [230, 20, 20] } else { [20, 20, 230] }));
        let mut out = Vec::new();
        let mut enc = JpegEncoder::new_with_quality(&mut out, 100);
        if let Some(o) = exif {
            // TIFF minimal : une seule entrée, l'orientation (0x0112, SHORT).
            let mut t = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
            t.extend([o, 0, 0, 0, 0, 0, 0, 0]);
            enc.set_exif_metadata(t).unwrap();
        }
        if let Some(p) = icc {
            enc.set_icc_profile(p).unwrap();
        }
        enc.write_image(img.as_raw(), 60, 40, ExtendedColorType::Rgb8).unwrap();
        let path = std::env::temp_dir().join(format!("pc-photo-{}-{name}.jpg", std::process::id()));
        std::fs::write(&path, out).unwrap();
        path
    }

    #[test]
    fn phone_photos_stand_upright() {
        // Orientation 6 : à tourner d'un quart de tour horaire, la gauche passe en haut.
        let path = two_colors(Some(6), None, "exif");
        let (img, _) = load(&path, true).unwrap();
        assert_eq!(img.dimensions(), (40, 60));
        assert!(img.get_pixel(20, 5)[0] > 200 && img.get_pixel(20, 55)[2] > 200);
        // Planche d'avant la correction : l'image reste comme elle était.
        assert_eq!(load(&path, false).unwrap().0.dimensions(), (60, 40));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn embedded_profile_is_used() {
        // Display P3, le profil des photos d'iPhone (courbe simplifiée : gamma 2,2).
        let xy = |x, y| CIExyY { x, y, Y: 1.0 };
        let gamma = ToneCurve::new(2.2);
        let prim = CIExyYTRIPLE { Red: xy(0.680, 0.320), Green: xy(0.265, 0.690), Blue: xy(0.150, 0.060) };
        let p3 = LProfile::new_rgb(&xy(0.3127, 0.3290), &prim, &[&gamma, &gamma, &gamma]).unwrap().icc().unwrap();
        let path = two_colors(None, Some(p3), "p3");
        let (img, profile) = load(&path, true).unwrap();
        let profile = profile.expect("profil lu");
        assert!(!profile.srgb);
        let color = Color::default();
        // Un orange P3 est plus vif que le même code en sRGB : le rouge monte, le bleu descend.
        let orange = RgbaImage::from_pixel(1, 1, image::Rgba([200, 100, 60, 255]));
        let fixed = color.for_output(&orange, Some(&profile)).unwrap();
        assert!(fixed.get_pixel(0, 0)[0] > 208 && fixed.get_pixel(0, 0)[2] < 55, "{:?}", fixed.get_pixel(0, 0));
        assert_eq!(color.for_screen(&orange, Some(&profile)), fixed);
        // Sans profil intégré, rien ne change.
        assert_eq!(color.for_output(&orange, None).unwrap(), orange);
        assert_eq!(img.dimensions(), (60, 40));
        // Un profil sRGB intégré ne retouche pas l'image.
        let srgb = Profile::embedded(LProfile::new_srgb().icc().unwrap()).unwrap();
        assert!(srgb.srgb);
        assert_eq!(color.for_output(&orange, Some(&srgb)).unwrap(), orange);
        let _ = std::fs::remove_file(&path);
    }
}
