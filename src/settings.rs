use std::fs::{self, File};
use std::io::{self, Write};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize};

use crate::library::CaptureMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AfterCapture {
    ShowLibrary,
    StayInBackground,
}

/// Erlaubte Mindeststellen der Nummer im Namen.
pub const NAME_DIGITS: RangeInclusive<usize> = 1..=6;
/// Erlaubte Breite der Vorschaubilder in Punkten.
pub const THUMB_SIZES: RangeInclusive<f32> = 100.0..=400.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub show_cursor: bool,
    pub window_shadow: bool,
    pub dim: bool,
    pub crosshair: bool,
    pub all_displays: bool,
    pub after_capture: AfterCapture,
    pub name_prefix: String,
    #[serde(deserialize_with = "any_number")]
    pub name_digits: usize,
    pub thumb_size: f32,
    pub hotkey_region: Option<String>,
    pub hotkey_window: Option<String>,
    pub hotkey_screen: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            show_cursor: true,
            window_shadow: false,
            dim: true,
            crosshair: true,
            all_displays: false,
            after_capture: AfterCapture::ShowLibrary,
            name_prefix: "screenshot_".to_string(),
            name_digits: 1,
            thumb_size: 180.0,
            hotkey_region: None,
            hotkey_window: None,
            hotkey_screen: None,
        }
    }
}

/// Ob Namen mit diesem Präfix beginnen dürfen; nur Leerraum zählt als leer.
pub fn is_valid_prefix(prefix: &str) -> bool {
    !prefix.trim().is_empty()
}

/// Auch negative und gebrochene Zahlen, damit sie nicht die ganze Datei ungültig
/// machen. Die Umwandlung mit `as` begrenzt sie auf `usize`.
fn any_number<'de, D: Deserializer<'de>>(deserializer: D) -> Result<usize, D::Error> {
    f64::deserialize(deserializer).map(|number| number as usize)
}

/// `~/Library/Application Support/Rustndrag/settings.json`; `None`, wenn `$HOME` fehlt.
pub fn default_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").filter(|home| !home.is_empty())?;
    Some(
        PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("Rustndrag")
            .join("settings.json"),
    )
}

/// `<datei><suffix>` im selben Ordner wie `path`.
fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(suffix);
    path.with_file_name(name)
}

impl Settings {
    pub fn hotkey(&self, mode: CaptureMode) -> Option<&str> {
        match mode {
            CaptureMode::Region => self.hotkey_region.as_deref(),
            CaptureMode::Window => self.hotkey_window.as_deref(),
            CaptureMode::Screen => self.hotkey_screen.as_deref(),
        }
    }

    pub fn set_hotkey(&mut self, mode: CaptureMode, hotkey: Option<String>) {
        match mode {
            CaptureMode::Region => self.hotkey_region = hotkey,
            CaptureMode::Window => self.hotkey_window = hotkey,
            CaptureMode::Screen => self.hotkey_screen = hotkey,
        }
    }

    /// Holt Werte außerhalb ihres Bereichs zurück. Ungültige Hotkeys bleiben
    /// stehen, sie werden in den Einstellungen gemeldet.
    fn corrected(mut self) -> Settings {
        if !is_valid_prefix(&self.name_prefix) {
            self.name_prefix = Settings::default().name_prefix;
        }
        self.name_digits = self
            .name_digits
            .clamp(*NAME_DIGITS.start(), *NAME_DIGITS.end());
        self.thumb_size = self
            .thumb_size
            .clamp(*THUMB_SIZES.start(), *THUMB_SIZES.end());
        self
    }

    /// Lädt die Einstellungen. Fehlt die Datei, gelten die Vorgaben. Werte
    /// außerhalb ihres Bereichs werden korrigiert. Eine defekte Datei wird nach
    /// `<datei>.bak` verschoben (eine ältere Sicherung wird ersetzt); deren Pfad
    /// ist der zweite Rückgabewert. Kann die Datei nicht gelesen oder nicht
    /// gesichert werden, bleibt sie liegen und es gelten die Vorgaben.
    pub fn load(path: &Path) -> (Settings, Option<PathBuf>) {
        let bytes = match fs::read(path) {
            Ok(text) => text,
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                return (Settings::default(), None);
            }
            Err(err) => {
                eprintln!(
                    "Einstellungen konnten nicht gelesen werden ({}): {err}",
                    path.display()
                );
                return (Settings::default(), None);
            }
        };
        match serde_json::from_slice(&bytes) {
            Ok(settings) => (Settings::corrected(settings), None),
            Err(parse_err) => {
                let backup = sibling(path, ".bak");
                match fs::rename(path, &backup) {
                    Ok(()) => {
                        eprintln!(
                            "Einstellungen sind defekt ({parse_err}); gesichert als {}",
                            backup.display()
                        );
                        (Settings::default(), Some(backup))
                    }
                    Err(err) => {
                        eprintln!(
                            "Einstellungen sind defekt ({parse_err}) und konnten nicht nach {} gesichert werden: {err}",
                            backup.display()
                        );
                        (Settings::default(), None)
                    }
                }
            }
        }
    }

    /// Schreibt über eine Temp-Datei im selben Ordner und benennt sie um.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent)?;
        }
        let tmp = sibling(path, ".tmp");
        let result = self.write_tmp(&tmp).and_then(|()| fs::rename(&tmp, path));
        if result.is_err() {
            // Der ursprüngliche Fehler zählt; ein Fehler beim Aufräumen nicht.
            if let Err(err) = fs::remove_file(&tmp)
                && err.kind() != io::ErrorKind::NotFound
            {
                eprintln!(
                    "Temp-Datei konnte nicht entfernt werden ({}): {err}",
                    tmp.display()
                );
            }
        }
        result
    }

    fn write_tmp(&self, tmp: &Path) -> io::Result<()> {
        let json = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
        let mut file = File::create(tmp)?;
        file.write_all(&json)?;
        file.sync_all()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_spec() {
        let s = Settings::default();
        assert!(s.show_cursor);
        assert!(!s.window_shadow);
        assert!(s.dim);
        assert!(s.crosshair);
        assert!(!s.all_displays);
        assert_eq!(s.after_capture, AfterCapture::ShowLibrary);
        assert_eq!(s.name_prefix, "screenshot_");
        assert_eq!(s.name_digits, 1);
        assert_eq!(s.thumb_size, 180.0);
        assert_eq!(s.hotkey_region, None);
        assert_eq!(s.hotkey_window, None);
        assert_eq!(s.hotkey_screen, None);
    }

    #[test]
    fn missing_fields_use_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, r#"{"dim": false}"#).unwrap();
        let (settings, backup) = Settings::load(&path);
        assert_eq!(backup, None);
        assert_eq!(
            settings,
            Settings {
                dim: false,
                ..Settings::default()
            }
        );
    }

    #[test]
    fn values_out_of_range_are_corrected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let load = |json: &str| {
            fs::write(&path, json).unwrap();
            let (settings, backup) = Settings::load(&path);
            assert_eq!(backup, None, "{json}");
            assert!(!settings.dim, "der Rest von {json} gilt weiter");
            settings
        };
        for (digits, corrected) in [("0", 1), ("-3", 1), ("4", 4), ("7", 6), ("1e30", 6)] {
            let settings = load(&format!(r#"{{"dim": false, "name_digits": {digits}}}"#));
            assert_eq!(settings.name_digits, corrected, "{digits}");
        }
        for (size, corrected) in [("-1", 100.), ("250.5", 250.5), ("1e300", 400.)] {
            let settings = load(&format!(r#"{{"dim": false, "thumb_size": {size}}}"#));
            assert_eq!(settings.thumb_size, corrected, "{size}");
        }
        for (prefix, corrected) in [("", "screenshot_"), ("  ", "screenshot_"), ("x ", "x ")] {
            let settings = load(&format!(r#"{{"dim": false, "name_prefix": "{prefix}"}}"#));
            assert_eq!(settings.name_prefix, corrected, "„{prefix}“");
        }
    }

    #[test]
    fn broken_settings_are_backed_up() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let bak = dir.path().join("settings.json.bak");
        fs::write(&bak, "älteres Backup").unwrap();
        fs::write(&path, "{ kaputt").unwrap();

        let (settings, backup) = Settings::load(&path);

        assert_eq!(settings, Settings::default());
        assert_eq!(backup, Some(bak.clone()));
        assert!(!path.exists());
        assert_eq!(fs::read_to_string(&bak).unwrap(), "{ kaputt");
    }

    #[test]
    fn non_utf8_settings_are_backed_up() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let bytes = [0xff, 0xfe];
        fs::write(&path, bytes).unwrap();

        let (settings, backup) = Settings::load(&path);

        let bak = dir.path().join("settings.json.bak");
        assert_eq!(settings, Settings::default());
        assert_eq!(backup, Some(bak.clone()));
        assert!(!path.exists());
        assert_eq!(fs::read(&bak).unwrap(), bytes);
    }

    #[test]
    fn missing_file_gives_defaults_without_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let (settings, backup) = Settings::load(&path);
        assert_eq!(settings, Settings::default());
        assert_eq!(backup, None);
        assert!(!dir.path().join("settings.json.bak").exists());
    }

    #[test]
    fn save_then_load_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        // Der Unterordner existiert noch nicht und wird von save angelegt.
        let path = dir.path().join("Rustndrag").join("settings.json");
        let settings = Settings {
            show_cursor: false,
            window_shadow: true,
            dim: false,
            crosshair: false,
            all_displays: true,
            after_capture: AfterCapture::StayInBackground,
            name_prefix: "bild_".to_string(),
            name_digits: 4,
            thumb_size: 240.5,
            hotkey_region: Some("cmd+shift+4".to_string()),
            hotkey_window: Some("cmd+shift+5".to_string()),
            hotkey_screen: None,
        };
        settings.save(&path).unwrap();

        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"stay_in_background\""), "{text}");
        assert!(!sibling(&path, ".tmp").exists());

        let (loaded, backup) = Settings::load(&path);
        assert_eq!(loaded, settings);
        assert_eq!(backup, None);
    }
}
