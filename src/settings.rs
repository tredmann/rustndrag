use std::fs::{self, File};
use std::io::{self, Write};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::edit::{Color, LINES, TEXT_SIZES};
use crate::library::CaptureMode;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AfterCapture {
    #[default]
    ShowLibrary,
    OpenEditor,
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
    #[serde(deserialize_with = "known_value")]
    pub after_capture: AfterCapture,
    pub name_prefix: String,
    #[serde(deserialize_with = "any_number")]
    pub name_digits: usize,
    #[serde(deserialize_with = "any_size")]
    pub thumb_size: f32,
    pub hotkey_region: Option<String>,
    pub hotkey_window: Option<String>,
    pub hotkey_screen: Option<String>,
    /// Zuletzt im Editor benutzt, Linie und Schrift in Punkten.
    #[serde(deserialize_with = "known_value")]
    pub edit_color: Color,
    #[serde(deserialize_with = "any_value")]
    pub edit_line: f64,
    #[serde(deserialize_with = "any_value")]
    pub edit_text_size: f64,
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
            edit_color: Color::Red,
            edit_line: 3.,
            edit_text_size: 20.,
        }
    }
}

/// Warum statt der gespeicherten Einstellungen die Vorgaben gelten.
#[derive(Debug)]
pub enum SettingsProblem {
    /// Die defekte Datei liegt jetzt hier.
    Reset(PathBuf),
    /// Die Datei liegt noch da, ihr Inhalt ist unbekannt.
    Unreadable { path: PathBuf, source: io::Error },
    /// Die defekte Datei liegt noch da und hat keine Sicherung.
    NotBackedUp { path: PathBuf, source: io::Error },
}

impl SettingsProblem {
    /// Speichern würde den einzigen Stand überschreiben, den es noch gibt.
    pub fn forbids_saving(&self) -> bool {
        !matches!(self, SettingsProblem::Reset(_))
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

/// Auch Zahlen, die nicht in `f32` passen. Direkt gelesen gälte die ganze Datei dann
/// als ungültig.
fn any_size<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    f64::deserialize(deserializer).map(|number| number as f32)
}

/// Ein unbekannter Wert, etwa aus einer neueren Version, soll nicht die ganze Datei
/// ungültig machen. Dann gilt die Vorgabe.
fn known_value<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned + Default,
{
    let value = Value::deserialize(deserializer)?;
    Ok(T::deserialize(value).unwrap_or_default())
}

/// Nimmt alles an. Was keine Zahl ist, wird zu einer, die `corrected` ersetzt.
fn any_value<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f64, D::Error> {
    Value::deserialize(deserializer).map(|value| value.as_f64().unwrap_or_default())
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
        if !LINES.contains(&self.edit_line) {
            self.edit_line = Settings::default().edit_line;
        }
        if !TEXT_SIZES.contains(&self.edit_text_size) {
            self.edit_text_size = Settings::default().edit_text_size;
        }
        self
    }

    /// Lädt die Einstellungen. Fehlt die Datei, gelten die Vorgaben. Werte
    /// außerhalb ihres Bereichs werden korrigiert. Eine defekte Datei wird nach
    /// `<datei>.bak` verschoben (eine ältere Sicherung wird ersetzt). Kann die
    /// Datei nicht gelesen oder nicht gesichert werden, bleibt sie liegen. In all
    /// diesen Fällen gelten die Vorgaben, der zweite Rückgabewert sagt warum.
    pub fn load(path: &Path) -> (Settings, Option<SettingsProblem>) {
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
                let problem = SettingsProblem::Unreadable {
                    path: path.to_path_buf(),
                    source: err,
                };
                return (Settings::default(), Some(problem));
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
                        (Settings::default(), Some(SettingsProblem::Reset(backup)))
                    }
                    Err(err) => {
                        eprintln!(
                            "Einstellungen sind defekt ({parse_err}) und konnten nicht nach {} gesichert werden: {err}",
                            backup.display()
                        );
                        let problem = SettingsProblem::NotBackedUp {
                            path: path.to_path_buf(),
                            source: err,
                        };
                        (Settings::default(), Some(problem))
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
        assert_eq!(s.edit_color, Color::Red);
        assert_eq!((s.edit_line, s.edit_text_size), (3., 20.));
    }

    /// Jeder unbekannte Wert fällt für sich zurück, der Rest der Datei gilt.
    #[test]
    fn unknown_editor_values_fall_back_one_by_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let load = |color: &str, line: &str, size: &str| {
            let json = format!(
                r#"{{"dim": false, "edit_color": {color}, "edit_line": {line}, "edit_text_size": {size}}}"#
            );
            fs::write(&path, &json).unwrap();
            let (settings, problem) = Settings::load(&path);
            assert!(problem.is_none(), "{json}: {problem:?}");
            assert!(!settings.dim, "{json}");
            (
                settings.edit_color,
                settings.edit_line,
                settings.edit_text_size,
            )
        };
        assert_eq!(load("\"blue\"", "8", "40.0"), (Color::Blue, 8., 40.));
        assert_eq!(load("\"pink\"", "8", "40"), (Color::Red, 8., 40.));
        assert_eq!(load("\"blue\"", "4", "40"), (Color::Blue, 3., 40.));
        assert_eq!(load("\"blue\"", "8", "-1e30"), (Color::Blue, 8., 20.));
        assert_eq!(load("7", "\"8\"", "null"), (Color::Red, 3., 20.));
        assert_eq!(load("null", "[]", "{}"), (Color::Red, 3., 20.));
    }

    #[test]
    fn what_follows_a_capture_is_kept_and_an_unknown_value_costs_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let load = |value: &str| {
            let json = format!(r#"{{"dim": false, "after_capture": {value}}}"#);
            fs::write(&path, &json).unwrap();
            let (settings, problem) = Settings::load(&path);
            assert!(problem.is_none(), "{json}: {problem:?}");
            assert!(!settings.dim, "{json}");
            settings.after_capture
        };
        assert_eq!(load("\"show_library\""), AfterCapture::ShowLibrary);
        assert_eq!(load("\"open_editor\""), AfterCapture::OpenEditor);
        assert_eq!(
            load("\"stay_in_background\""),
            AfterCapture::StayInBackground
        );
        for unknown in ["\"share\"", "7", "null", "{}"] {
            assert_eq!(load(unknown), AfterCapture::ShowLibrary, "{unknown}");
        }

        let chosen = Settings {
            after_capture: AfterCapture::OpenEditor,
            ..Settings::default()
        };
        chosen.save(&path).unwrap();
        assert_eq!(Settings::load(&path).0, chosen);
    }

    #[test]
    fn missing_fields_use_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, r#"{"dim": false}"#).unwrap();
        let (settings, problem) = Settings::load(&path);
        assert!(problem.is_none(), "{problem:?}");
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
            let (settings, problem) = Settings::load(&path);
            assert!(problem.is_none(), "{json}: {problem:?}");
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

        let (settings, problem) = Settings::load(&path);

        assert_eq!(settings, Settings::default());
        assert!(matches!(problem, Some(SettingsProblem::Reset(at)) if at == bak));
        assert!(!path.exists());
        assert_eq!(fs::read_to_string(&bak).unwrap(), "{ kaputt");
    }

    #[test]
    fn non_utf8_settings_are_backed_up() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let bytes = [0xff, 0xfe];
        fs::write(&path, bytes).unwrap();

        let (settings, problem) = Settings::load(&path);

        let bak = dir.path().join("settings.json.bak");
        assert_eq!(settings, Settings::default());
        assert!(matches!(problem, Some(SettingsProblem::Reset(at)) if at == bak));
        assert!(!path.exists());
        assert_eq!(fs::read(&bak).unwrap(), bytes);
    }

    #[test]
    fn unreadable_settings_stay_where_they_are() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        // Einen Ordner kann auch ein Administrator nicht als Datei lesen.
        fs::create_dir(&path).unwrap();
        let (settings, problem) = Settings::load(&path);
        assert_eq!(settings, Settings::default());
        let problem = problem.expect("nicht gemeldet");
        assert!(matches!(&problem, SettingsProblem::Unreadable { path: at, .. } if *at == path));
        assert!(problem.forbids_saving());
        assert!(path.is_dir());
    }

    #[test]
    fn broken_settings_without_a_backup_stay_where_they_are() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, "{ kaputt").unwrap();
        // Ein Ordner an dieser Stelle verhindert die Sicherung.
        fs::create_dir(dir.path().join("settings.json.bak")).unwrap();
        let (settings, problem) = Settings::load(&path);
        assert_eq!(settings, Settings::default());
        let problem = problem.expect("nicht gemeldet");
        assert!(matches!(&problem, SettingsProblem::NotBackedUp { path: at, .. } if *at == path));
        assert!(problem.forbids_saving());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{ kaputt");
    }

    #[test]
    fn missing_file_gives_defaults_without_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let (settings, problem) = Settings::load(&path);
        assert_eq!(settings, Settings::default());
        assert!(problem.is_none(), "{problem:?}");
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
            edit_color: Color::Violet,
            edit_line: 12.,
            edit_text_size: 64.,
        };
        settings.save(&path).unwrap();

        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"stay_in_background\""), "{text}");
        assert!(!sibling(&path, ".tmp").exists());

        let (loaded, problem) = Settings::load(&path);
        assert_eq!(loaded, settings);
        assert!(problem.is_none(), "{problem:?}");
    }
}
