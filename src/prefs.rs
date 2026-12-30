//! Réglages enregistrés automatiquement (et dernière planche), dans
//! %APPDATA%\PlancheContact\reglages.json sous Windows, ~/Library/Application Support/PlancheContact
//! sur Mac, ~/.config/PlancheContact sous Linux (à côté de l'exe en version portable).

use crate::icc::Intent;
use crate::model::{Format, Settings, Shape};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct SavedDesign {
    pub path: PathBuf,
    /// Page du PDF (0 pour une image).
    #[serde(default)]
    pub page: u32,
    pub count: u32,
    pub width_mm: f32,
    pub rotated: bool,
    /// Format fixe (largeur / hauteur), image recadrée.
    #[serde(default)]
    pub frame: Option<f32>,
    #[serde(default = "center")]
    pub pan: [f32; 2],
    /// Orientation de l'appareil photo appliquée. Absent des planches plus anciennes : l'image
    /// s'y ouvre comme avant, car elle a pu être redressée à la main.
    #[serde(default)]
    pub upright: bool,
}

fn center() -> [f32; 2] {
    [0.5, 0.5]
}

/// Planche enregistrée sous un nom : designs + mise en page.
#[derive(Serialize, Deserialize, Clone)]
pub struct SavedPlanche {
    pub margin: f32,
    pub gap: f32,
    pub pages: usize,
    pub shape: Shape,
    /// Absent des planches plus anciennes : elles gardent la forme choisie.
    #[serde(default)]
    pub shape_auto: bool,
    pub show_contour: bool,
    pub magnet: bool,
    pub bleed: f32,
    pub mirror: bool,
    #[serde(default)]
    pub corners: bool,
    pub designs: Vec<SavedDesign>,
}

impl SavedPlanche {
    pub fn settings(&self) -> Settings {
        Settings {
            margin: self.margin,
            gap: self.gap,
            pages: self.pages.max(1),
            shape: self.shape,
            shape_auto: self.shape_auto,
            show_contour: self.show_contour,
            magnet: self.magnet,
            bleed: self.bleed,
            mirror: self.mirror,
            corners: self.corners,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Prefs {
    pub margin: f32,
    pub gap: f32,
    pub pages: usize,
    pub shape: Shape,
    pub shape_auto: bool,
    pub show_contour: bool,
    pub magnet: bool,
    pub bleed: f32,
    pub mirror: bool,
    pub corners: bool,
    pub import_mm: f32,
    /// Taille des nouvelles images d'après leurs proportions (magnet, mug), sinon `import_mm`.
    pub import_auto: bool,
    pub zoom: f32,
    pub printer: String,
    pub src_icc: Option<PathBuf>,
    pub out_icc: Option<PathBuf>,
    pub intent: Intent,
    pub softproof: bool,
    pub bpc: bool,
    pub gain: [i32; 3],
    pub brightness: i32,
    pub contrast: i32,
    pub designs: Vec<SavedDesign>,
    /// Formats proposés au recadrage (magnet, mug…).
    pub formats: Vec<Format>,
    /// Format appliqué aux nouvelles images (nom), ou aucun.
    pub import_format: Option<String>,
    /// Windows : réglages du pilote choisis à la dernière impression (imprimante → DEVMODE en
    /// hexadécimal).
    pub driver_settings: std::collections::BTreeMap<String, String>,
}

impl Default for Prefs {
    fn default() -> Self {
        let s = Settings::default();
        Self {
            margin: s.margin,
            gap: s.gap,
            pages: s.pages,
            shape: s.shape,
            shape_auto: s.shape_auto,
            show_contour: s.show_contour,
            magnet: s.magnet,
            bleed: s.bleed,
            mirror: s.mirror,
            corners: s.corners,
            import_mm: 75.0,
            import_auto: true,
            zoom: 1.0,
            printer: String::new(),
            src_icc: None,
            out_icc: None,
            intent: Intent::default(),
            softproof: false,
            bpc: true,
            gain: [0; 3],
            brightness: 0,
            contrast: 0,
            designs: Vec::new(),
            formats: Format::defaults(),
            import_format: None,
            driver_settings: Default::default(),
        }
    }
}

/// Dossier des réglages. Version portable : à côté de l'exe (dossier « PlancheContact-donnees »).
pub fn dir() -> PathBuf {
    if cfg!(feature = "portable") {
        if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("PlancheContact-donnees"))) {
            return d;
        }
    }
    config_base().unwrap_or_else(std::env::temp_dir).join("PlancheContact")
}

/// Dossier des réglages des applications pour l'utilisateur.
fn config_base() -> Option<PathBuf> {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library").join("Application Support"))
    } else {
        var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|h| h.join(".config")))
    }
}

fn file() -> PathBuf {
    dir().join("reglages.json")
}

fn planches_dir() -> PathBuf {
    dir().join("planches")
}

/// Nom de fichier sans caractères interdits par Windows.
fn safe(name: &str) -> String {
    name.trim()
        .chars()
        .map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c })
        .collect()
}

/// Noms des planches enregistrées, triés.
pub fn list_planches() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(planches_dir())
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "json"))
                .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().to_string()))
                .collect()
        })
        .unwrap_or_default();
    v.sort_by_key(|s| s.to_lowercase());
    v
}

pub fn save_planche(name: &str, p: &SavedPlanche) -> Result<String, String> {
    let name = safe(name);
    if name.is_empty() {
        return Err("donne un nom à la planche".into());
    }
    std::fs::create_dir_all(planches_dir()).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(p).map_err(|e| e.to_string())?;
    std::fs::write(planches_dir().join(format!("{name}.json")), json).map_err(|e| e.to_string())?;
    Ok(name)
}

pub fn load_planche(name: &str) -> Result<SavedPlanche, String> {
    let s = std::fs::read_to_string(planches_dir().join(format!("{}.json", safe(name)))).map_err(|e| e.to_string())?;
    serde_json::from_str(&s).map_err(|e| e.to_string())
}

pub fn delete_planche(name: &str) -> Result<(), String> {
    std::fs::remove_file(planches_dir().join(format!("{}.json", safe(name)))).map_err(|e| e.to_string())
}

pub fn load() -> Prefs {
    std::fs::read_to_string(file())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(json: &str) {
    let f = file();
    if let Some(dir) = f.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // Écriture dans un fichier temporaire puis renommage : jamais de fichier à moitié écrit.
    let tmp = f.with_extension("json.tmp");
    if std::fs::write(&tmp, json).is_ok() {
        let _ = std::fs::rename(&tmp, &f);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_files_still_open() {
        // Réglages d'avant : le choix automatique s'active. Planche d'avant : sa forme est gardée.
        let p: Prefs = serde_json::from_str(r#"{"margin":3.0,"shape":"Rect","import_mm":200.0}"#).unwrap();
        assert!(p.shape_auto && p.import_auto && p.import_mm == 200.0 && p.margin == 3.0);
        let old = r#"{"margin":3.0,"gap":3.0,"pages":1,"shape":"Ellipse","show_contour":true,"magnet":true,"bleed":1.5,"mirror":false,"designs":[]}"#;
        let s = serde_json::from_str::<SavedPlanche>(old).unwrap().settings();
        assert!(!s.shape_auto && s.shape == Shape::Ellipse);
        let d: SavedDesign = serde_json::from_str(r#"{"path":"a.jpg","count":2,"width_mm":75.0,"rotated":true}"#).unwrap();
        assert!(!d.upright);
    }
}
