use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use chrono::Local;
use image::{Rgba, RgbaImage};
use rustndrag::library::{BrokenReason, CaptureMode, Meta, NewEntry, Store};
use rustndrag::ui::language::{Language, set_language};
use rustndrag::ui::strings;
use serde_json::{Map, Value};

fn sample_image() -> RgbaImage {
    RgbaImage::from_fn(7, 5, |x, y| {
        Rgba([x as u8 * 30, y as u8 * 40, 200, (x * y) as u8 + 100])
    })
}

fn sample_meta(name: &str) -> Meta {
    Meta {
        version: 1,
        name: name.to_string(),
        captured_at: Local::now(),
        mode: CaptureMode::Region,
        app_name: Some("Safari".to_string()),
        window_title: None,
        // Absichtlich falsch: `add` muss die Maße aus dem Bild übernehmen.
        width: 0,
        height: 0,
        scale: 2.0,
        extra: Map::new(),
    }
}

fn new_entry(name: &str) -> NewEntry {
    NewEntry {
        image: sample_image(),
        meta: sample_meta(name),
    }
}

fn names_in(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(root)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn add_then_load_roundtrips() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path().to_path_buf()).unwrap();
    let added = store.add(new_entry("Test")).unwrap();
    assert_eq!((added.meta.width, added.meta.height), (7, 5));

    let loaded = store.load().unwrap();
    assert!(loaded.broken.is_empty());
    assert_eq!(loaded.entries.len(), 1);
    let entry = &loaded.entries[0];
    assert_eq!(entry.id, added.id);
    assert_eq!(entry.meta, added.meta);
    assert_eq!(
        entry.file_size,
        fs::metadata(entry.original_path()).unwrap().len()
    );

    let pixels = image::open(entry.original_path()).unwrap().to_rgba8();
    assert_eq!(pixels, sample_image());
}

#[test]
fn entry_id_has_timestamp_and_four_hex_chars() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path().to_path_buf()).unwrap();
    let entry = store.add(new_entry("Id")).unwrap();
    // YYYYMMDD-HHMMSS-mmm-xxxx
    let parts: Vec<&str> = entry.id.split('-').collect();
    assert_eq!(parts.len(), 4, "{}", entry.id);
    let lengths: Vec<usize> = parts.iter().map(|p| p.len()).collect();
    assert_eq!(lengths, [8, 6, 3, 4]);
    assert!(
        parts
            .iter()
            .all(|p| p.chars().all(|c| c.is_ascii_hexdigit()))
    );
}

#[test]
fn open_creates_missing_root() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("a").join("b").join("Library");
    Store::open(root.clone()).unwrap();
    assert!(root.is_dir());
}

#[test]
fn reasons_of_broken_entries_are_german() {
    set_language(Language::German);
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().to_path_buf()).unwrap();
    std::fs::create_dir(dir.path().join("ohne")).unwrap();
    std::fs::create_dir(dir.path().join("kaputt")).unwrap();
    std::fs::write(dir.path().join("kaputt").join("meta.json"), "{").unwrap();

    for (name, edits) in [("alt", "{"), ("neu", r#"{"version":2}"#)] {
        let entry = store.add(new_entry(name)).unwrap();
        fs::write(entry.dir.join("edits.json"), edits).unwrap();
        fs::rename(entry.dir, dir.path().join(name)).unwrap();
    }

    let mut reasons: Vec<_> = store
        .load()
        .unwrap()
        .broken
        .into_iter()
        .map(|(dir, reason)| strings::broken_reason(&dir, &reason))
        .collect();
    reasons.sort();
    assert_eq!(
        reasons,
        [
            "alt: edits.json ist ungültig (Zeile 1, Spalte 1)",
            "kaputt: meta.json ist ungültig (Zeile 1, Spalte 1)",
            "neu: Mit einer neueren Version von Rustndrag bearbeitet",
            "ohne: meta.json fehlt",
        ]
    );
}

/// Ist die ganze Library weg, etwa ein getrenntes Laufwerk, gilt kein Eintrag als gelöscht.
#[test]
fn entries_of_a_missing_library_do_not_count_as_deleted() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path().join("library")).unwrap();
    fs::create_dir(tmp.path().join("library/defekt")).unwrap();
    assert!(store.contains("defekt"));
    assert!(!store.contains("weg"));
    fs::remove_dir_all(tmp.path().join("library")).unwrap();
    assert!(store.contains("weg"));
}

#[test]
fn broken_entries_are_reported_and_kept() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path().to_path_buf()).unwrap();
    let good = store.add(new_entry("Gut")).unwrap();

    let bad_meta = tmp.path().join("bad-meta");
    fs::create_dir(&bad_meta).unwrap();
    fs::write(bad_meta.join("meta.json"), "{ kaputt").unwrap();
    fs::write(bad_meta.join("original.png"), b"x").unwrap();

    let no_png = tmp.path().join("no-png");
    fs::create_dir(&no_png).unwrap();
    fs::copy(good.dir.join("meta.json"), no_png.join("meta.json")).unwrap();

    let loaded = store.load().unwrap();
    assert_eq!(loaded.entries.len(), 1);
    assert_eq!(loaded.entries[0].id, good.id);
    let mut broken: Vec<_> = loaded.broken.iter().map(|(p, _)| p.clone()).collect();
    broken.sort();
    assert_eq!(broken, vec![bad_meta.clone(), no_png.clone()]);
    assert!(bad_meta.join("meta.json").exists() && bad_meta.join("original.png").exists());
    assert!(no_png.join("meta.json").exists());
}

#[test]
fn unfinished_entries_are_reported_and_kept() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path().to_path_buf()).unwrap();
    let left = tmp.path().join(".tmp-abc");
    fs::create_dir(&left).unwrap();
    let loaded = store.load().unwrap();
    assert!(loaded.entries.is_empty());
    let [(dir, BrokenReason::Unfinished)] = &loaded.broken[..] else {
        panic!("{:?}", loaded.broken);
    };
    assert_eq!(*dir, left);
    assert!(left.exists());
}

/// Während des Ladens wird ständig gespeichert, mit einem Klon wie in der App.
#[test]
fn running_saves_do_not_count_as_unfinished() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path().to_path_buf()).unwrap();
    let saving = std::thread::spawn({
        let store = store.clone();
        move || {
            for _ in 0..40 {
                store.add(new_entry("Neu")).unwrap();
            }
        }
    });
    while !saving.is_finished() {
        let broken = store.load().unwrap().broken;
        assert!(broken.is_empty(), "{broken:?}");
    }
    saving.join().unwrap();
    assert_eq!(store.load().unwrap().entries.len(), 40);
}

#[test]
fn rename_keeps_original_and_unknown_fields() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path().to_path_buf()).unwrap();
    let added = store.add(new_entry("Alt")).unwrap();
    let before = fs::read(added.original_path()).unwrap();

    // Ein bloß zusätzliches Feld einer späteren Programmversion, ohne neue Nummer.
    let meta_path = added.dir.join("meta.json");
    let mut json: Map<String, Value> =
        serde_json::from_slice(&fs::read(&meta_path).unwrap()).unwrap();
    json.insert("folder".into(), "Arbeit".into());
    fs::write(&meta_path, serde_json::to_vec_pretty(&json).unwrap()).unwrap();

    let mut entry = store.load().unwrap().entries.remove(0);
    store.rename(&mut entry, "Neu").unwrap();
    assert_eq!(entry.meta.name, "Neu");

    assert_eq!(fs::read(entry.original_path()).unwrap(), before);
    let after: Map<String, Value> = serde_json::from_slice(&fs::read(&meta_path).unwrap()).unwrap();
    assert_eq!(after["folder"], "Arbeit");
    assert_eq!(after["version"], 1);
    assert_eq!(after["name"], "Neu");
    assert!(!added.dir.join("meta.json.tmp").exists());
    assert_eq!(store.load().unwrap().entries[0].meta.name, "Neu");
}

/// Der Rest einer neueren Datei darf anders aussehen, auch unlesbar für diese Version.
#[test]
fn newer_metadata_is_reported_and_left_alone() {
    for other_layout in [false, true] {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::open(tmp.path().to_path_buf()).unwrap();
        let entry = store.add(new_entry("a")).unwrap();
        let path = entry.dir.join("meta.json");
        let mut json: Map<String, Value> =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        if other_layout {
            json.clear();
            json.insert("name".into(), vec!["a"].into());
        }
        json.insert("version".into(), 2.into());
        let content = serde_json::to_vec(&json).unwrap();
        fs::write(&path, &content).unwrap();

        let loaded = store.load().unwrap();
        assert!(loaded.entries.is_empty());
        let [(dir, reason)] = &loaded.broken[..] else {
            panic!("{:?}", loaded.broken);
        };
        let text = strings::broken_reason(dir, reason);
        let expected = ": Stammt aus einer neueren Version von Rustndrag";
        assert!(text.ends_with(expected), "{text}");
        assert_eq!(fs::read(&path).unwrap(), content);
        assert!(entry.original_path().exists());
    }
}

#[test]
fn rename_rejects_empty_name() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path().to_path_buf()).unwrap();
    let mut entry = store.add(new_entry("Alt")).unwrap();
    assert!(store.rename(&mut entry, "   ").is_err());
    assert_eq!(entry.meta.name, "Alt");
    assert_eq!(store.load().unwrap().entries[0].meta.name, "Alt");
}

#[test]
fn failed_add_leaves_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("Library");
    let store = Store::open(root.clone()).unwrap();
    fs::set_permissions(&root, fs::Permissions::from_mode(0o555)).unwrap();
    let result = store.add(new_entry("Nope"));
    // Berechtigungen zurücksetzen, damit das Temp-Verzeichnis aufgeräumt werden kann.
    fs::set_permissions(&root, fs::Permissions::from_mode(0o755)).unwrap();

    assert!(result.is_err());
    let loaded = store.load().unwrap();
    assert!(loaded.entries.is_empty());
    assert!(loaded.broken.is_empty());
    assert!(names_in(&root).is_empty());
}

#[test]
fn finder_files_are_ignored() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path().to_path_buf()).unwrap();
    fs::write(tmp.path().join(".DS_Store"), b"x").unwrap();
    fs::write(tmp.path().join("notizen.txt"), b"x").unwrap();
    let loaded = store.load().unwrap();
    assert!(loaded.entries.is_empty());
    assert!(loaded.broken.is_empty());
}
