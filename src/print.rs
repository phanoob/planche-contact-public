//! Impression directe, par craft-print (bibliothèque des applis Craft), sans PowerShell.
//! - Windows : la fenêtre de réglages du pilote (papier, qualité, miroir…) s'ouvre, puis chaque
//!   page part en pixels A4 à 300 dpi (GDI). Les réglages choisis sont gardés pour la fois
//!   suivante, imprimante par imprimante.
//! - Mac et Linux : planche envoyée en PDF A4 à CUPS, à taille réelle.

/// Renvoie (liste des imprimantes, imprimante par défaut). Ne questionne pas les pilotes :
/// une imprimante réseau en veille ne fait pas attendre.
pub fn list_printers() -> (Vec<String>, String) {
    let list = craft_print::printer_queues();
    let default = list.iter().find(|p| p.default).map(|p| p.name.clone()).unwrap_or_default();
    (list.into_iter().map(|p| p.name).collect(), default)
}

/// Sous Windows, on imprime des pages en pixels ; ailleurs, un PDF.
pub const SEND_PDF: bool = !cfg!(windows);

/// A4 en points (1/72 de pouce).
#[cfg(windows)]
const A4_PT: (f64, f64) = (210.0 / 25.4 * 72.0, 297.0 / 25.4 * 72.0);

/// Champs du DEVMODE de Windows (structure publique, avant la partie privée du pilote).
#[cfg(windows)]
mod devmode {
    const FIELDS: usize = 72;
    const ORIENTATION: usize = 76;
    const PAPER_SIZE: usize = 78;
    const COPIES: usize = 86;
    const DM_ORIENTATION: u32 = 0x1;
    const DM_PAPERSIZE: u32 = 0x2;
    const DM_COPIES: u32 = 0x100;

    fn get16(b: &[u8], at: usize) -> Option<i16> {
        b.get(at..at + 2).map(|w| i16::from_le_bytes([w[0], w[1]]))
    }

    /// Les mêmes réglages, sur papier A4 en portrait (comme l'ancienne impression).
    pub fn a4_portrait(dm: &craft_print::rgb::DevMode) -> Option<craft_print::rgb::DevMode> {
        let mut b = dm.as_bytes().to_vec();
        let fields = u32::from_le_bytes(b.get(FIELDS..FIELDS + 4)?.try_into().ok()?);
        b.get_mut(FIELDS..FIELDS + 4)?.copy_from_slice(&(fields | DM_ORIENTATION | DM_PAPERSIZE).to_le_bytes());
        b.get_mut(ORIENTATION..ORIENTATION + 2)?.copy_from_slice(&1i16.to_le_bytes()); // DMORIENT_PORTRAIT
        b.get_mut(PAPER_SIZE..PAPER_SIZE + 2)?.copy_from_slice(&9i16.to_le_bytes()); // DMPAPER_A4
        craft_print::rgb::DevMode::from_bytes(b).ok()
    }

    /// Nombre d'exemplaires choisi dans la fenêtre du pilote (1 s'il n'en dit rien).
    pub fn copies(dm: &craft_print::rgb::DevMode) -> u32 {
        let b = dm.as_bytes();
        let fields = b.get(FIELDS..FIELDS + 4).map_or(0, |w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]));
        if fields & DM_COPIES == 0 {
            return 1;
        }
        get16(b, COPIES).map_or(1, |n| n.clamp(1, 999) as u32)
    }
}

/// Ouvre la fenêtre de réglages du pilote, puis imprime les pages (A4, 300 dpi, déjà converties
/// pour l'imprimante si `app_color`). `saved` : réglages gardés de la fois précédente (texte
/// hexadécimal). Renvoie les réglages choisis, à garder pour la prochaine fois, et le nombre
/// d'exemplaires demandé dans la fenêtre du pilote.
#[cfg(windows)]
pub fn print_pages(
    printer: &str,
    pages: &[image::RgbImage],
    saved: Option<&str>,
    parent: Option<isize>,
    app_color: bool,
) -> Result<(String, u32), String> {
    use craft_print::rgb;
    let start = saved
        .and_then(|h| rgb::DevMode::from_hex(h).ok())
        .map(Ok)
        .unwrap_or_else(|| rgb::default_settings(printer))
        .map_err(|e| e.to_string())?;
    let start = devmode::a4_portrait(&start).unwrap_or(start);
    let Some(dm) = rgb::settings_dialog(printer, Some(&start), parent).map_err(|e| e.to_string())? else {
        return Err("annulée".into());
    };
    send_pages(printer, &dm, pages, app_color, None)?;
    Ok((dm.to_hex(), devmode::copies(&dm)))
}

/// Envoie les pages avec ces réglages (vérifie d'abord que le papier est A4).
/// `output_file` : imprimer dans un fichier (pilotes qui écrivent des fichiers, et tests).
#[cfg(windows)]
fn send_pages(
    printer: &str,
    dm: &craft_print::rgb::DevMode,
    pages: &[image::RgbImage],
    app_color: bool,
    output_file: Option<&str>,
) -> Result<(), String> {
    use craft_print::rgb;
    let page = rgb::page(printer, Some(dm)).map_err(|e| e.to_string())?;
    let (pw, ph) = page.paper;
    if (pw - A4_PT.0).abs() > 4.0 || (ph - A4_PT.1).abs() > 4.0 {
        let mm = |v: f64| (v / 72.0 * 25.4).round();
        return Err(format!(
            "le papier choisi fait {} × {} mm : choisis A4 en portrait dans les réglages de l'imprimante",
            mm(pw),
            mm(ph)
        ));
    }
    let copies = devmode::copies(dm);
    for (i, img) in pages.iter().enumerate() {
        let title = if pages.len() > 1 { format!("Planche Contact – page {}", i + 1) } else { "Planche Contact".to_string() };
        let job = rgb::Job {
            printer,
            settings: Some(dm),
            title: &title,
            output_file,
            copies,
            // Couleurs déjà converties par le profil de sortie : le pilote ne doit pas les
            // reconvertir. Sinon, ses propres réglages de couleur s'appliquent.
            color_policy: if app_color { rgb::ColorPolicy::ApplicationManaged } else { rgb::ColorPolicy::DriverManaged },
            primitives: &[],
        };
        let image = rgb::RgbImage { width: img.width(), height: img.height(), data: img.as_raw() };
        rgb::print(&job, &image, (0.0, 0.0, A4_PT.0, A4_PT.1)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Mac et Linux : envoie la planche (PDF A4) à CUPS, à taille réelle. Pas de fenêtre de
/// réglages : papier et qualité sont les réglages par défaut de l'imprimante (préférences du
/// système, ou interface de CUPS sur http://localhost:631).
#[cfg(not(windows))]
pub fn print_pdf(printer: &str, pdf: &[u8]) -> Result<(), String> {
    let job = craft_print::Job {
        printer: (!printer.is_empty()).then(|| printer.to_string()),
        title: "Planche Contact".into(),
        scaling: craft_print::Scaling::Exact,
        ..craft_print::Job::default()
    };
    craft_print::submit(pdf, &job).map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// Impression réelle dans un fichier, par « Microsoft Print to PDF » (`PRINT_TEST=1`) :
    /// papier A4, position et couleurs des pixels envoyés.
    #[test]
    fn print_to_pdf_file() {
        if std::env::var("PRINT_TEST").is_err() {
            return;
        }
        let printer = "Microsoft Print to PDF";
        let dm = craft_print::rgb::default_settings(printer).unwrap();
        let dm = devmode::a4_portrait(&dm).unwrap();
        // A4 à 300 dpi : fond blanc, carré rouge de 20 mm à 10 mm du coin haut gauche,
        // carré bleu de 20 mm à 10 mm du coin bas droit.
        let px = |mm: f64| (mm / 25.4 * 300.0).round() as u32;
        let (w, h) = (px(210.0), px(297.0));
        let mut img = image::RgbImage::from_pixel(w, h, image::Rgb([255, 255, 255]));
        for y in px(10.0)..px(30.0) {
            for x in px(10.0)..px(30.0) {
                img.put_pixel(x, y, image::Rgb([220, 30, 30]));
                img.put_pixel(w - 1 - x, h - 1 - y, image::Rgb([30, 60, 200]));
            }
        }
        let out = std::env::temp_dir().join("planche-contact-print-test.pdf");
        let _ = std::fs::remove_file(&out);
        send_pages(printer, &dm, &[img], false, Some(out.to_str().unwrap())).unwrap();
        // Le spouleur écrit le fichier un peu après.
        for _ in 0..100 {
            if std::fs::metadata(&out).is_ok_and(|m| m.len() > 0) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
        let bytes = std::fs::read(&out).unwrap();
        let pdf = craft_pdf::open(std::sync::Arc::new(bytes), None).unwrap();
        let page = &pdf.pages()[0];
        let (pw, ph) = page.render_dimensions();
        println!("page {pw} x {ph} pt");
        assert!((pw as f64 - A4_PT.0).abs() < 2.0 && (ph as f64 - A4_PT.1).abs() < 2.0, "pas A4");
        // Rendu à 1 pixel par point : vérifie les deux carrés au centre (20 mm = 56,7 pt).
        let opts = craft_pdf::raster::Options { background: [255; 4], ..Default::default() };
        let r = craft_pdf::raster::render(page, &craft_pdf::raster::RenderCache::new(), &Default::default(), &opts).unwrap();
        let at = |x_mm: f64, y_mm: f64| {
            let (x, y) = ((x_mm / 25.4 * 72.0) as usize, (y_mm / 25.4 * 72.0) as usize);
            let i = (y * r.width as usize + x) * 4;
            [r.bytes()[i], r.bytes()[i + 1], r.bytes()[i + 2]]
        };
        let (red, blue, white) = (at(20.0, 20.0), at(190.0, 277.0), at(105.0, 148.0));
        // Bords : 1 mm à l'intérieur et 1 mm à l'extérieur de chaque carré.
        let edges = [at(11.0, 11.0), at(9.0, 9.0), at(29.0, 29.0), at(31.0, 31.0), at(181.0, 268.0), at(179.0, 266.0)];
        println!("rouge {red:?} bleu {blue:?} blanc {white:?} bords {edges:?}");
        let near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(x, y)| (*x as i32 - y as i32).abs() <= 12);
        assert!(near(red, [220, 30, 30]) && near(blue, [30, 60, 200]) && near(white, [255; 3]));
        assert!(near(edges[0], [220, 30, 30]) && near(edges[1], [255; 3]) && near(edges[2], [220, 30, 30]) && near(edges[3], [255; 3]));
        assert!(near(edges[4], [30, 60, 200]) && near(edges[5], [255; 3]));
    }

    /// Papier obtenu avec chaque imprimante une fois l'A4 demandé (`PRINT_TEST=1`), sans imprimer.
    #[test]
    fn a4_on_each_printer() {
        if std::env::var("PRINT_TEST").is_err() {
            return;
        }
        for (name, _) in [list_printers()].iter().flat_map(|(l, d)| l.iter().map(move |n| (n.clone(), d.clone()))) {
            let r = craft_print::rgb::default_settings(&name).and_then(|dm| {
                let before = craft_print::rgb::page(&name, Some(&dm))?.paper;
                let a4 = devmode::a4_portrait(&dm).unwrap();
                let after = craft_print::rgb::page(&name, Some(&a4))?;
                Ok((before, after.paper, after.dpi, devmode::copies(&a4)))
            });
            println!("{name}: {r:?}");
        }
    }
}
