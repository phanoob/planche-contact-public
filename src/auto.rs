//! Choix automatiques à l'import, d'après l'image : découpe ronde ou carrée, et taille.

use crate::model::Format;
use image::RgbaImage;

/// À partir de ce rapport (côté long / côté court), l'image est un bandeau fait pour un mug.
const WIDE: f32 = 2.2;
/// Écart de proportions accepté pour reconnaître un format (une photo 4:3 n'est pas un magnet 75 × 55).
const SAME_RATIO: f32 = 0.02;

/// Le dessin est-il un disque (ou un ovale) posé sur un fond uni ou transparent ?
pub fn is_round(img: &RgbaImage) -> bool {
    if img.width() < 16 || img.height() < 16 {
        return false;
    }
    // Petite copie : largement assez pour une silhouette, et rapide même sur une grande image.
    let small;
    let img = if img.width().max(img.height()) > 256 {
        let k = 256.0 / img.width().max(img.height()) as f32;
        let side = |n: u32| ((n as f32 * k).round() as u32).max(1);
        small = image::imageops::thumbnail(img, side(img.width()), side(img.height()));
        &small
    } else {
        img
    };
    let (w, h) = (img.width(), img.height());

    // Le fond est ce qu'on voit dans les quatre coins, s'ils sont pareils.
    let corners = [(1, 1), (w - 2, 1), (1, h - 2), (w - 2, h - 2)].map(|(x, y)| img.get_pixel(x, y).0);
    let clear = corners.iter().all(|c| c[3] < 32);
    let differs = |p: [u8; 4], q: [u8; 4]| (0..4).any(|i| p[i].abs_diff(q[i]) > 30);
    if !clear && corners.iter().any(|&c| differs(c, corners[0])) {
        return false;
    }
    let drawn = |x: u32, y: u32| {
        let p = img.get_pixel(x, y).0;
        if clear { p[3] >= 128 } else { differs(p, corners[0]) }
    };

    // Boîte autour du dessin.
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if drawn(x, y) {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
            }
        }
    }
    if x1 <= x0 || y1 <= y0 {
        return false;
    }
    let (cx, cy) = ((x0 + x1) as f32 / 2.0, (y0 + y1) as f32 / 2.0);
    let (rx, ry) = ((x1 - x0) as f32 / 2.0, (y1 - y0) as f32 / 2.0);
    let (fw, fh) = (w as f32 / 2.0, h as f32 / 2.0);
    // Le trait rond passe au bord de l'image : le disque doit la remplir presque…
    let fill = (rx / fw).min(ry / fh);
    // … et être assez centré pour ne pas être entamé.
    let off = (((cx - fw) / fw).powi(2) + ((cy - fh) / fh).powi(2)).sqrt();
    if fill < 0.75 || off + (rx / fw).max(ry / fh) > 1.04 {
        return false;
    }

    // Silhouette : vu de l'extérieur, le premier point dessiné doit être près de l'ovale partout.
    // La tolérance laisse passer une rondelle de bois, pas un médaillon dont les ornements dépassent.
    const N: usize = 180;
    let on_edge = (0..N)
        .filter(|i| {
            let (s, c) = (*i as f32 / N as f32 * std::f32::consts::TAU).sin_cos();
            let mut t = 1.45f32;
            while t > 0.5 {
                let (x, y) = (cx + c * rx * t, cy + s * ry * t);
                if x >= 0.0 && y >= 0.0 && x < w as f32 && y < h as f32 && drawn(x as u32, y as u32) {
                    break;
                }
                t -= 0.005;
            }
            (0.88..=1.08).contains(&t)
        })
        .count();
    on_edge * 100 >= N * 93
}

/// Côté long (mm) à donner à une nouvelle image d'après ses proportions :
/// celui du format qui lui ressemble, ou `None` si aucun ne correspond.
pub fn long_side(aspect: f32, formats: &[Format]) -> Option<f32> {
    let ratio = |w: f32, h: f32| w.max(h) / w.min(h).max(0.1);
    let a = aspect.max(1.0 / aspect);
    // Les formats de l'utilisateur d'abord, puis magnet et mug même s'il les a supprimés.
    let known: Vec<Format> = formats.iter().cloned().chain(Format::defaults()).collect();
    let gap = |f: &Format| (ratio(f.w, f.h) / a - 1.0).abs();
    let nearest = |keep: &dyn Fn(&Format) -> bool| {
        known.iter().filter(|f| keep(f)).min_by(|x, y| gap(x).total_cmp(&gap(y))).map(|f| f.w.max(f.h))
    };
    nearest(&|f| gap(f) <= SAME_RATIO).or_else(|| if a >= WIDE { nearest(&|f| ratio(f.w, f.h) >= WIDE) } else { None })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    const CLEAR: [u8; 4] = [0, 0, 0, 0];
    const WHITE: [u8; 4] = [255, 255, 255, 255];
    const RED: [u8; 4] = [200, 40, 40, 255];

    /// Image dont chaque point est choisi d'après sa distance au centre (1 = bord de l'ovale inscrit).
    fn radial(w: u32, h: u32, f: impl Fn(f32) -> [u8; 4]) -> RgbaImage {
        RgbaImage::from_fn(w, h, |x, y| {
            let (u, v) = ((x as f32 + 0.5) / w as f32 * 2.0 - 1.0, (y as f32 + 0.5) / h as f32 * 2.0 - 1.0);
            Rgba(f((u * u + v * v).sqrt()))
        })
    }

    #[test]
    fn round_designs() {
        // Logo rond détouré, sur fond blanc, avec un peu de marge, et ovale.
        assert!(is_round(&radial(1200, 1200, |d| if d <= 1.0 { RED } else { CLEAR })));
        assert!(is_round(&radial(1200, 1200, |d| if d <= 1.0 { RED } else { WHITE })));
        assert!(is_round(&radial(600, 600, |d| if d <= 0.85 { RED } else { WHITE })));
        assert!(is_round(&radial(900, 600, |d| if d <= 0.98 { RED } else { CLEAR })));
        // Rondelle de bois : bord irrégulier.
        let wood = RgbaImage::from_fn(900, 900, |x, y| {
            let (u, v) = (x as f32 / 450.0 - 1.0, y as f32 / 450.0 - 1.0);
            let edge = 0.95 + 0.035 * (v.atan2(u) * 5.0).sin();
            Rgba(if u.hypot(v) < edge { RED } else { CLEAR })
        });
        assert!(is_round(&wood));
        // Simple cercle : l'intérieur est de la couleur du fond.
        assert!(is_round(&radial(800, 800, |d| if (0.94..=0.99).contains(&d) { RED } else { WHITE })));
    }

    #[test]
    fn other_designs_stay_square() {
        // Image pleine, unie ou avec des coins différents.
        assert!(!is_round(&RgbaImage::from_pixel(500, 500, Rgba(RED))));
        assert!(!is_round(&RgbaImage::from_fn(500, 500, |x, y| Rgba([(x / 2) as u8, (y / 2) as u8, 90, 255]))));
        // Carré avec une marge blanche, losange, et petit rond perdu dans une grande image.
        let at = |x: u32, y: u32| (x as f32 / 250.0 - 1.0, y as f32 / 250.0 - 1.0);
        let ink = |yes: bool| Rgba(if yes { RED } else { WHITE });
        assert!(!is_round(&RgbaImage::from_fn(500, 500, |x, y| ink(at(x, y).0.abs().max(at(x, y).1.abs()) < 0.9))));
        assert!(!is_round(&RgbaImage::from_fn(500, 500, |x, y| ink(at(x, y).0.abs() + at(x, y).1.abs() < 0.95))));
        assert!(!is_round(&radial(500, 500, |d| if d <= 0.4 { RED } else { WHITE })));
        // Médaillon avec un cartouche qui dépasse en bas : un trait rond le couperait.
        let tag = |x: u32, y: u32| at(x, y).1 > 0.7 && at(x, y).1 < 0.95 && at(x, y).0.abs() < 0.85;
        assert!(!is_round(&RgbaImage::from_fn(500, 500, |x, y| ink(at(x, y).0.hypot(at(x, y).1) < 0.95 || tag(x, y)))));
        // Image vide ou minuscule.
        assert!(!is_round(&RgbaImage::new(500, 500)));
        assert!(!is_round(&RgbaImage::new(1, 1)));
    }

    #[test]
    fn size_follows_proportions() {
        let mine = vec![Format { name: "Mug (vrai)".into(), w: 200.0, h: 70.0 }];
        // Magnet reconnu dans les deux sens, même absent de la liste ; débord compris aussi.
        assert_eq!(long_side(75.0 / 55.0, &mine), Some(75.0));
        assert_eq!(long_side(55.0 / 75.0, &mine), Some(75.0));
        assert_eq!(long_side(78.0 / 58.0, &mine), Some(75.0));
        // Bandeaux : taille du mug.
        for a in [200.0 / 70.0, 200.0 / 75.0, 2.4, 3.5, 0.35] {
            assert_eq!(long_side(a, &mine), Some(200.0));
        }
        // Photo 4:3 ou 3:2, carré : la taille réglée reste.
        for a in [4.0 / 3.0, 1.5, 1.0, 16.0 / 9.0] {
            assert_eq!(long_side(a, &mine), None);
        }
        // Un format de l'utilisateur est reconnu aussi.
        let mine = vec![Format { name: "Dessous de verre".into(), w: 95.0, h: 95.0 }];
        assert_eq!(long_side(1.0, &mine), Some(95.0));
    }
}
