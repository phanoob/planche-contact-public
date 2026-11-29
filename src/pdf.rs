//! Lecture des PDF : chaque page devient une image.
//! - Partout : craft-pdf (lecteur Hayro en Rust, rien à installer).
//! - Windows : si craft-pdf échoue ou signale un manque (image illisible, contenu tronqué),
//!   le moteur PDF intégré à Windows (Windows.Data.Pdf) prend le relais.

use image::RgbaImage;
use std::path::Path;

/// Côté le plus long de l'image rendue, en pixels (≈ 1000 dpi pour un magnet de 75 mm).
const LONG_SIDE_PX: f64 = 3000.0;

pub fn is_pdf(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

#[cfg(windows)]
mod win {
    use super::*;
    use windows::core::HSTRING;
    use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
    use windows::Storage::StorageFile;
    use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};

    fn err(e: windows::core::Error) -> String {
        e.message().to_string()
    }

    fn open(path: &Path) -> Result<PdfDocument, String> {
        let abs = std::path::absolute(path).map_err(|e| e.to_string())?;
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(abs.as_os_str()))
            .and_then(|op| op.join())
            .map_err(err)?;
        PdfDocument::LoadFromFileAsync(&file).and_then(|op| op.join()).map_err(|e| {
            if e.code().0 as u32 == 0x8007_052B {
                "PDF protégé par un mot de passe".to_string()
            } else {
                err(e)
            }
        })
    }

    pub fn page_count(path: &Path) -> Result<u32, String> {
        open(path)?.PageCount().map_err(err)
    }

    pub fn render(path: &Path, index: u32) -> Result<RgbaImage, String> {
        let doc = open(path)?;
        let page = doc.GetPage(index).map_err(err)?;
        let size = page.Size().map_err(err)?;
        let (w, h) = (size.Width.max(1.0) as f64, size.Height.max(1.0) as f64);
        let k = LONG_SIDE_PX / w.max(h);
        let opts = PdfPageRenderOptions::new().map_err(err)?;
        opts.SetDestinationWidth((w * k).round() as u32).map_err(err)?;
        opts.SetDestinationHeight((h * k).round() as u32).map_err(err)?;
        let stream = InMemoryRandomAccessStream::new().map_err(err)?;
        page.RenderWithOptionsToStreamAsync(&stream, &opts)
            .and_then(|op| op.join())
            .map_err(err)?;
        // Le rendu est un PNG dans le flux mémoire.
        let len = stream.Size().map_err(err)? as u32;
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).map_err(err)?).map_err(err)?;
        reader.LoadAsync(len).and_then(|op| op.join()).map_err(err)?;
        let mut buf = vec![0u8; len as usize];
        reader.ReadBytes(&mut buf).map_err(err)?;
        image::load_from_memory(&buf).map(|i| i.to_rgba8()).map_err(|e| e.to_string())
    }
}

/// Lecteur craft-pdf.
mod craft {
    use super::*;
    use craft_pdf::raster::{self, Options, RenderCache};
    use std::sync::Arc;

    fn open(path: &Path) -> Result<craft_pdf::syntax::Pdf, String> {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        craft_pdf::open(Arc::new(bytes), None).map_err(|e| {
            let msg = format!("{e:?}");
            if msg.contains("Decrypt") || msg.contains("Password") || msg.contains("Encrypt") {
                "PDF protégé par un mot de passe".to_string()
            } else {
                format!("PDF illisible ({e})")
            }
        })
    }

    pub fn page_count(path: &Path) -> Result<u32, String> {
        let n = open(path)?.pages().len();
        if n == 0 { Err("PDF sans page".into()) } else { Ok(n as u32) }
    }

    /// La page, et `true` si le lecteur a signalé un manque (image illisible, contenu tronqué).
    pub fn render(path: &Path, index: u32) -> Result<(RgbaImage, bool), String> {
        let pdf = open(path)?;
        let pages = pdf.pages();
        let page = pages.get(index as usize).ok_or("page introuvable")?;
        let (w, h) = page.render_dimensions();
        let k = (LONG_SIDE_PX / f64::from(w.max(h)).max(1.0)) as f32;
        // Fond blanc, comme le moteur de Windows : la transparence devient blanche.
        let opts = Options { scale: [k, k], background: [255; 4], ..Options::default() };
        let r = raster::render(page, &RenderCache::new(), &Default::default(), &opts).map_err(|e| format!("rendu impossible ({e:?})"))?;
        let flawed = !r.diagnostics.is_empty();
        let (rw, rh) = (r.width, r.height);
        // Fond opaque : les pixels prémultipliés valent les pixels ordinaires.
        let img = RgbaImage::from_raw(rw, rh, r.bytes().to_vec()).ok_or("rendu incomplet")?;
        Ok((img, flawed))
    }
}

/// Nombre de pages du PDF.
pub fn page_count(path: &Path) -> Result<u32, String> {
    run(path, |p| {
        let r = craft::page_count(p);
        #[cfg(windows)]
        if r.is_err() {
            if let Ok(n) = win::page_count(p) {
                return Ok(n);
            }
        }
        r
    })
}

/// Page `index` (à partir de 0) rendue en image.
pub fn render(path: &Path, index: u32) -> Result<RgbaImage, String> {
    run(path, move |p| {
        let r = craft::render(p, index);
        #[cfg(windows)]
        if !matches!(r, Ok((_, false))) {
            if let Ok(img) = win::render(p, index) {
                return Ok(img);
            }
        }
        r.map(|(img, _)| img)
    })
}

/// Plusieurs pages, rendues en parallèle (un PDF lourd, avec dégradés et transparences, peut
/// demander plusieurs secondes par page).
pub fn render_pages(path: &Path, pages: &[u32]) -> Vec<Result<RgbaImage, String>> {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 8);
    let mut out: Vec<Option<Result<RgbaImage, String>>> = (0..pages.len()).map(|_| None).collect();
    for (chunk_pages, chunk_out) in pages.chunks(threads).zip(out.chunks_mut(threads)) {
        std::thread::scope(|s| {
            let handles: Vec<_> = chunk_pages.iter().map(|&p| s.spawn(move || render(path, p))).collect();
            for (h, slot) in handles.into_iter().zip(chunk_out.iter_mut()) {
                *slot = Some(h.join().unwrap_or_else(|_| Err("erreur interne du lecteur PDF".into())));
            }
        });
    }
    out.into_iter().map(|r| r.unwrap_or_else(|| Err("page non rendue".into()))).collect()
}

/// Exécute dans un fil à part : les appels Windows attendent des opérations asynchrones ;
/// on évite de bloquer la fenêtre.
fn run<T: Send>(path: &Path, f: impl FnOnce(&Path) -> Result<T, String> + Send) -> Result<T, String> {
    std::thread::scope(|s| s.spawn(|| f(path)).join().unwrap_or_else(|_| Err("erreur interne du lecteur PDF".into())))
}

#[cfg(test)]
mod tests {
    #[test]
    fn render_a_pdf() {
        let Ok(p) = std::env::var("PDF_TEST") else { return };
        let p = std::path::Path::new(&p);
        let n = super::page_count(p).unwrap();
        let img = super::render(p, 0).unwrap();
        println!("{n} page(s), page 1 = {} x {}", img.width(), img.height());
        img.save(std::env::temp_dir().join("pdf-page1.png")).unwrap();
    }

    /// Compare craft-pdf et le moteur de Windows : `PDF_COMPARE` = chemins séparés par « | ».
    #[cfg(windows)]
    #[test]
    fn compare_engines() {
        let Ok(list) = std::env::var("PDF_COMPARE") else { return };
        let out = std::env::temp_dir().join("pdf-compare");
        std::fs::create_dir_all(&out).unwrap();
        for (i, p) in list.split('|').enumerate() {
            let p = std::path::Path::new(p);
            let t = std::time::Instant::now();
            let c = super::craft::render(p, 0);
            let tc = t.elapsed();
            let t = std::time::Instant::now();
            let w = super::win::render(p, 0);
            let tw = t.elapsed();
            let nc = super::craft::page_count(p);
            let nw = super::win::page_count(p);
            let name = p.file_name().unwrap().to_string_lossy();
            match (c, w) {
                (Ok((c, flawed)), Ok(w)) => {
                    let w2 = if (w.width(), w.height()) != (c.width(), c.height()) {
                        image::imageops::resize(&w, c.width(), c.height(), image::imageops::FilterType::Triangle)
                    } else {
                        w.clone()
                    };
                    let (mut sum, mut big) = (0u64, 0u64);
                    for (a, b) in c.pixels().zip(w2.pixels()) {
                        let d: u32 = (0..3).map(|k| (a[k] as i32 - b[k] as i32).unsigned_abs()).sum();
                        sum += d as u64;
                        if d > 96 {
                            big += 1;
                        }
                    }
                    let n = (c.width() * c.height()) as f64;
                    println!(
                        "{i} {name}: pages {nc:?}/{nw:?}  craft {}x{} {:?}{}  win {}x{} {:?}  écart moyen {:.2}/255  pixels très différents {:.3} %",
                        c.width(), c.height(), tc, if flawed { " MANQUE" } else { "" }, w.width(), w.height(), tw,
                        sum as f64 / n / 3.0, big as f64 / n * 100.0
                    );
                    c.save(out.join(format!("{i}-craft.png"))).unwrap();
                    w2.save(out.join(format!("{i}-win.png"))).unwrap();
                }
                (c, w) => println!("{i} {name}: craft {:?} / win {:?}", c.map(|_| ()), w.map(|_| ())),
            }
        }
    }
}
