use std::fs::{self, File};
use std::path::Path;
use std::time::{Duration, SystemTime};

use chrono::Local;
use gpui::{ClipboardItem, Image, ImageFormat};
use image::{Rgba, RgbaImage};
use rustndrag::library::{CaptureMode, Entry, Meta, NewEntry, Store};
use rustndrag::output::{
    cleanup_drag_files, clipboard_item, prepare_drag_file, remove_drag_files, safe_file_name,
    sweep_drag_files,
};
use rustndrag::thumbs::{
    ThumbError, load_thumbnail, remove_thumbnail, sweep_thumbnails, thumbnail,
};
use serde_json::Map;

fn add_entry(store: &Store, name: &str, width: u32, height: u32) -> Entry {
    let image = RgbaImage::from_fn(width, height, |x, y| {
        Rgba([(x % 251) as u8, (y % 241) as u8, 90, 255])
    });
    let meta = Meta {
        version: 1,
        name: name.to_string(),
        captured_at: Local::now(),
        mode: CaptureMode::Region,
        app_name: None,
        window_title: None,
        width: 0,
        height: 0,
        scale: 2.0,
        extra: Map::new(),
    };
    store.add(NewEntry { image, meta }).unwrap()
}

fn set_age(path: &Path, age: Duration) {
    File::open(path)
        .unwrap()
        .set_modified(SystemTime::now() - age)
        .unwrap();
}

/// Ersetzt den Inhalt, ohne dass es an der Änderungszeit zu sehen ist.
fn write_unnoticed(path: &Path, bytes: &[u8]) {
    let modified = fs::metadata(path).unwrap().modified().unwrap();
    fs::write(path, bytes).unwrap();
    File::open(path).unwrap().set_modified(modified).unwrap();
}

fn dimensions(path: &Path) -> (u32, u32) {
    image::image_dimensions(path).unwrap()
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn file_names_are_safe() {
    assert_eq!(safe_file_name("Rechnung 12/2026"), "Rechnung 12-2026");
    assert_eq!(safe_file_name("a:b"), "a-b");
    assert_eq!(safe_file_name(".versteckt"), "versteckt");
    assert_eq!(safe_file_name("  "), "screenshot");
    assert_eq!(safe_file_name("Übersicht 🎉"), "Übersicht 🎉");
    assert!(safe_file_name(&"ü".repeat(400)).len() <= 200);
}

#[test]
fn control_characters_and_trimming() {
    assert_eq!(safe_file_name("a\nb\0c"), "a b c");
    assert_eq!(safe_file_name("\n.. . name \t"), "name");
    assert_eq!(safe_file_name("..."), "screenshot");
    assert_eq!(safe_file_name("\0\n"), "screenshot");
    // Der Schnitt bei 200 Bytes darf kein Leerzeichen am Ende hinterlassen.
    let name = format!("{} b", "a".repeat(199));
    assert_eq!(safe_file_name(&name), "a".repeat(199));
    let long = "ü".repeat(400);
    assert_eq!(safe_file_name(&long), "ü".repeat(100));
}

#[test]
fn drag_file_has_entry_name_and_same_bytes() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path().join("lib")).unwrap();
    let entry = add_entry(&store, "Rechnung 12/2026", 20, 10);
    // Ein Klon auf APFS würde den alten Zeitstempel behalten.
    set_age(&entry.original_path(), Duration::from_secs(7 * 24 * 3600));
    let cache = tmp.path().join("cache");

    let path = prepare_drag_file(&entry, &entry.original_path(), &cache).unwrap();

    assert_eq!(
        path,
        cache
            .join("drag")
            .join(&entry.id)
            .join("Rechnung 12-2026.png")
    );
    assert_eq!(
        fs::read(&path).unwrap(),
        fs::read(entry.original_path()).unwrap()
    );
    let age = SystemTime::now()
        .duration_since(fs::metadata(&path).unwrap().modified().unwrap())
        .unwrap();
    assert!(age < Duration::from_secs(60), "Zeitstempel ist {age:?} alt");
    // Das Original bleibt unberührt, meta.json wird nie exportiert.
    let original_age = SystemTime::now()
        .duration_since(
            fs::metadata(entry.original_path())
                .unwrap()
                .modified()
                .unwrap(),
        )
        .unwrap();
    assert!(original_age > Duration::from_secs(24 * 3600));
    assert_eq!(names_in(path.parent().unwrap()), ["Rechnung 12-2026.png"]);
}

/// Herausgegeben wird die übergebene Datei, nicht das Original.
#[test]
fn drag_file_and_clipboard_take_the_given_source() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path().join("lib")).unwrap();
    let entry = add_entry(&store, "Bild", 8, 8);
    let source = entry.dir.join("edited.png");
    fs::write(&source, b"bearbeitet").unwrap();

    let dragged = prepare_drag_file(&entry, &source, &tmp.path().join("cache")).unwrap();

    assert_eq!(dragged.file_name().unwrap(), "Bild.png");
    assert_eq!(fs::read(dragged).unwrap(), b"bearbeitet");
    let expected = Image::from_bytes(ImageFormat::Png, b"bearbeitet".to_vec());
    assert_eq!(
        clipboard_item(&source).unwrap(),
        ClipboardItem::new_image(&expected)
    );
}

#[test]
fn renamed_entry_replaces_old_drag_file() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path().join("lib")).unwrap();
    let mut entry = add_entry(&store, "alt", 8, 8);
    let cache = tmp.path().join("cache");
    let old = prepare_drag_file(&entry, &entry.original_path(), &cache).unwrap();

    store.rename(&mut entry, "neu").unwrap();
    let new = prepare_drag_file(&entry, &entry.original_path(), &cache).unwrap();

    assert!(!old.exists());
    assert_eq!(new.file_name().unwrap(), "neu.png");
    assert_eq!(names_in(new.parent().unwrap()), ["neu.png"]);
}

#[test]
fn thumbnail_keeps_aspect_ratio() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path().join("lib")).unwrap();
    let entry = add_entry(&store, "gross", 2000, 1000);
    let cache = tmp.path().join("cache");

    let path = thumbnail(&entry.id, &entry.original_path(), &cache).unwrap();

    assert_eq!(path, cache.join("thumbs").join(format!("{}.png", entry.id)));
    assert_eq!(dimensions(&path), (512, 256));
    assert_eq!(names_in(path.parent().unwrap()).len(), 1);
}

#[test]
fn small_images_are_not_upscaled() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path().join("lib")).unwrap();
    let entry = add_entry(&store, "klein", 40, 30);

    let path = thumbnail(&entry.id, &entry.original_path(), &tmp.path().join("cache")).unwrap();

    assert_eq!(dimensions(&path), (40, 30));
}

#[test]
fn extreme_aspect_ratio_keeps_one_pixel() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path().join("lib")).unwrap();
    let entry = add_entry(&store, "schmal", 5000, 1);

    let path = thumbnail(&entry.id, &entry.original_path(), &tmp.path().join("cache")).unwrap();

    assert_eq!(dimensions(&path), (512, 1));
}

#[test]
fn existing_thumbnail_is_reused() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path().join("lib")).unwrap();
    let entry = add_entry(&store, "x", 100, 100);
    let cache = tmp.path().join("cache");
    let path = thumbnail(&entry.id, &entry.original_path(), &cache).unwrap();
    // Wird das Original erneut dekodiert, schlägt das hier fehl.
    write_unnoticed(&entry.original_path(), b"kein png");
    let before = fs::read(&path).unwrap();

    let again = thumbnail(&entry.id, &entry.original_path(), &cache).unwrap();

    assert_eq!(again, path);
    assert_eq!(fs::read(&again).unwrap(), before);
}

#[test]
fn damaged_thumbnail_is_generated_once_more() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path().join("lib")).unwrap();
    let entry = add_entry(&store, "x", 1024, 512);
    let original = fs::read(entry.original_path()).unwrap();
    let cache = tmp.path().join("cache");
    let path = thumbnail(&entry.id, &entry.original_path(), &cache).unwrap();
    let whole = fs::read(&path).unwrap();
    for damaged in [&b""[..], b"kein png", &whole[..whole.len() / 2]] {
        write_unnoticed(&path, damaged);
        let image = load_thumbnail(&entry.id, &entry.original_path(), &cache).unwrap();
        assert_eq!(image.dimensions(), (512, 256));
        assert_eq!(fs::read(&path).unwrap(), whole);
    }
    assert_eq!(fs::read(entry.original_path()).unwrap(), original);
}

#[test]
fn damaged_thumbnail_of_a_damaged_original_fails_and_keeps_the_original() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path().join("lib")).unwrap();
    let entry = add_entry(&store, "x", 100, 100);
    let cache = tmp.path().join("cache");
    let path = thumbnail(&entry.id, &entry.original_path(), &cache).unwrap();
    write_unnoticed(&path, b"kein png");
    write_unnoticed(&entry.original_path(), b"auch keins");
    let result = load_thumbnail(&entry.id, &entry.original_path(), &cache);
    assert!(matches!(result, Err(ThumbError::Original(_))), "{result:?}");
    assert_eq!(fs::read(entry.original_path()).unwrap(), b"auch keins");
    assert!(!path.exists());
}

#[test]
fn failed_thumbnail_leaves_no_temp_file() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path().join("lib")).unwrap();
    let entry = add_entry(&store, "kaputt", 10, 10);
    fs::write(entry.original_path(), b"kein png").unwrap();
    let cache = tmp.path().join("cache");

    assert!(thumbnail(&entry.id, &entry.original_path(), &cache).is_err());

    let thumbs = cache.join("thumbs");
    assert!(!thumbs.exists() || names_in(&thumbs).is_empty());
}

#[test]
fn cleanup_removes_only_old_files() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = tmp.path().join("cache");
    let drag = cache.join("drag");
    fs::create_dir_all(drag.join("a")).unwrap();
    fs::create_dir_all(drag.join("b")).unwrap();
    fs::write(drag.join("a/alt.png"), b"x").unwrap();
    fs::write(drag.join("b/neu.png"), b"x").unwrap();
    fs::write(drag.join("b/auch-alt.png"), b"x").unwrap();
    let outside = cache.join("thumbs");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("t.png"), b"x").unwrap();
    set_age(&drag.join("a/alt.png"), Duration::from_secs(3 * 3600));
    set_age(&drag.join("b/auch-alt.png"), Duration::from_secs(3 * 3600));
    set_age(&outside.join("t.png"), Duration::from_secs(3 * 3600));

    cleanup_drag_files(&cache, Duration::from_secs(3600)).unwrap();

    assert!(!drag.join("a").exists(), "leerer Ordner bleibt liegen");
    assert_eq!(names_in(&drag.join("b")), ["neu.png"]);
    assert!(outside.join("t.png").exists());
}

#[test]
fn cleanup_without_drag_folder_is_ok() {
    let tmp = tempfile::tempdir().unwrap();
    cleanup_drag_files(tmp.path(), Duration::from_secs(1)).unwrap();
}

fn touch(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, "x").unwrap();
}

/// Führte ein Link aus dem Cache hinaus, träfe das Löschen fremde Dateien.
#[test]
fn removing_copies_never_leaves_the_cache() {
    let tmp = tempfile::tempdir().unwrap();
    let foreign = tmp.path().join("fremd");
    touch(&foreign.join("a.png"));
    touch(&foreign.join("a/a.png"));
    let cache = tmp.path().join("cache");
    fs::create_dir(&cache).unwrap();
    for name in ["thumbs", "drag"] {
        std::os::unix::fs::symlink(&foreign, cache.join(name)).unwrap();
    }
    assert!(remove_thumbnail("a", &cache).is_err());
    assert!(remove_drag_files("a", &cache).is_err());
    assert!(sweep_thumbnails(&cache, |_| false).is_err());
    assert!(sweep_drag_files(&cache, |_| false).is_err());

    // Ein Link auf Höhe der Id.
    let cache = tmp.path().join("cache2");
    fs::create_dir_all(cache.join("drag")).unwrap();
    std::os::unix::fs::symlink(&foreign, cache.join("drag/a")).unwrap();
    assert!(remove_drag_files("a", &cache).is_err());
    sweep_drag_files(&cache, |_| false).unwrap();

    touch(&cache.join("thumbs/b.png"));
    for id in ["..", ".", "", "../../fremd/a", "/", "a/"] {
        assert!(remove_thumbnail(id, &cache).is_err(), "{id:?}");
        assert!(remove_drag_files(id, &cache).is_err(), "{id:?}");
    }
    assert!(foreign.join("a.png").exists() && foreign.join("a/a.png").exists());
    assert!(cache.join("thumbs/b.png").exists());
}

#[test]
fn removing_copies_that_do_not_exist_is_ok() {
    let tmp = tempfile::tempdir().unwrap();
    remove_thumbnail("a", tmp.path()).unwrap();
    remove_drag_files("a", tmp.path()).unwrap();
    fs::create_dir_all(tmp.path().join("thumbs")).unwrap();
    fs::create_dir_all(tmp.path().join("drag")).unwrap();
    remove_thumbnail("a", tmp.path()).unwrap();
    remove_drag_files("a", tmp.path()).unwrap();
}

#[test]
fn sweep_keeps_existing_entries_and_foreign_files() {
    let tmp = tempfile::tempdir().unwrap();
    let path = |name: &str| tmp.path().join(name);
    let kept = [
        "thumbs/da.png",
        "thumbs/notiz.txt",
        "drag/da/x.png",
        "drag/lose",
    ]
    .map(path);
    let gone = ["thumbs/weg.png", "drag/weg/x.png"].map(path);
    kept.iter().chain(&gone).for_each(|path| touch(path));
    sweep_thumbnails(tmp.path(), |id| id == "da").unwrap();
    sweep_drag_files(tmp.path(), |id| id == "da").unwrap();
    assert!(kept.iter().all(|path| path.exists()));
    assert!(gone.iter().all(|path| !path.exists()));
}

/// Führte der Ordner als Link in die Library, wären beim Aufräumen die Originale weg.
#[test]
fn preparing_a_drag_never_touches_what_a_link_points_to() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path().join("library")).unwrap();
    let entry = add_entry(&store, "Bild", 8, 6);
    let before = names_in(&entry.dir);
    let link = |to: &Path, at: &Path| std::os::unix::fs::symlink(to, at).unwrap();

    let cache = tmp.path().join("cache");
    fs::create_dir(&cache).unwrap();
    link(&tmp.path().join("library"), &cache.join("drag"));
    assert!(prepare_drag_file(&entry, &entry.original_path(), &cache).is_err());
    assert_eq!(names_in(&entry.dir), before);

    let cache = tmp.path().join("cache2");
    fs::create_dir_all(cache.join("drag")).unwrap();
    link(&entry.dir, &cache.join("drag").join(&entry.id));
    assert!(prepare_drag_file(&entry, &entry.original_path(), &cache).is_err());
    assert_eq!(names_in(&entry.dir), before);

    // Auch die Datei selbst kann ein Link sein, hier auf ein fremdes Original.
    let other = add_entry(&store, "Anderes", 20, 10);
    let original = fs::read(other.original_path()).unwrap();
    let cache = tmp.path().join("cache3");
    let dir = cache.join("drag").join(&entry.id);
    fs::create_dir_all(&dir).unwrap();
    link(&other.original_path(), &dir.join("Bild.png"));
    prepare_drag_file(&entry, &entry.original_path(), &cache).unwrap();
    assert_eq!(fs::read(other.original_path()).unwrap(), original);
}

#[test]
fn cleanup_does_not_follow_a_linked_drag_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path().join("library")).unwrap();
    let entry = add_entry(&store, "Bild", 8, 6);
    let before = names_in(&entry.dir);
    for name in &before {
        set_age(&entry.dir.join(name), Duration::from_secs(1000));
    }
    let cache = tmp.path().join("cache");
    fs::create_dir(&cache).unwrap();
    std::os::unix::fs::symlink(tmp.path().join("library"), cache.join("drag")).unwrap();
    assert!(cleanup_drag_files(&cache, Duration::from_secs(10)).is_err());
    assert_eq!(names_in(&entry.dir), before);
}

/// Beim Start laufen beide zugleich über denselben Ordner.
#[test]
fn cleanup_and_sweep_do_not_disturb_each_other() {
    for _ in 0..10 {
        let tmp = tempfile::tempdir().unwrap();
        for id in 0..200 {
            let file = tmp.path().join(format!("drag/{id}/x.png"));
            touch(&file);
            set_age(&file, Duration::from_secs(1000));
        }
        std::thread::scope(|scope| {
            let sweep = scope.spawn(|| sweep_drag_files(tmp.path(), |_| false));
            let cleanup = scope.spawn(|| cleanup_drag_files(tmp.path(), Duration::from_secs(10)));
            sweep.join().unwrap().unwrap();
            cleanup.join().unwrap().unwrap();
        });
        assert_eq!(names_in(&tmp.path().join("drag")), [""; 0]);
    }
}
