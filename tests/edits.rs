//! `edits.json` und `edited.png`: speichern, prüfen, neu erzeugen, abwarten.

use std::fs::{self, File};
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use chrono::Local;
use futures::FutureExt;
use futures::executor::block_on;
use image::imageops::crop_imm;
use image::{Rgba, RgbaImage};
use rustndrag::edit::{Color, Edits, Object, PixelRect, Rect, Shape};
use rustndrag::library::{
    BrokenReason, CaptureMode, EDITED_FILE, EDITS_FILE, Entry, Meta, NewEntry, Output, OutputError,
    Stamp, Store, StoreError,
};
use rustndrag::thumbs::load_thumbnail;
use serde_json::{Map, Value};
use tempfile::TempDir;

const SCALE: f32 = 2.0;

fn picture(width: u32, height: u32, blue: u8) -> RgbaImage {
    RgbaImage::from_fn(width, height, |x, y| Rgba([x as u8, y as u8, blue, 255]))
}

fn library() -> (TempDir, Store, Entry) {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path().join("library")).unwrap();
    let meta = Meta {
        version: 1,
        name: "Bild".to_string(),
        captured_at: Local::now(),
        mode: CaptureMode::Region,
        app_name: None,
        window_title: None,
        width: 0,
        height: 0,
        scale: SCALE,
        extra: Map::new(),
    };
    let image = picture(100, 80, 90);
    let entry = store.add(NewEntry { image, meta }).unwrap();
    (tmp, store, entry)
}

fn crop(x: u32, y: u32, w: u32, h: u32) -> Edits {
    Edits {
        crop: Some(PixelRect { x, y, w, h }),
        objects: vec![],
    }
}

/// Rahmen und Text, der Text ragt aus jedem kleinen Zuschnitt hinaus.
fn objects(crop: Option<PixelRect>) -> Edits {
    let rect = Rect {
        x: 20.,
        y: 20.,
        w: 40.,
        h: 30.,
    };
    let text = Shape::Text {
        at: rustndrag::edit::Point { x: 30., y: 5. },
        text: "Geheim".to_string(),
        size: 12.,
    };
    Edits {
        crop,
        objects: vec![
            Object {
                shape: Shape::Rect { rect, line: 3. },
                color: Color::Red,
            },
            Object {
                shape: text,
                color: Color::Blue,
            },
        ],
    }
}

fn save(store: &Store, entry: &Entry, edits: &Edits) -> Result<Entry, Arc<StoreError>> {
    store.save_edits(entry, edits, store.announce(&entry.id))
}

fn output(store: &Store, entry: &Entry) -> Result<Output, OutputError> {
    block_on(store.output(entry))
}

fn pixels(path: &Path) -> RgbaImage {
    image::open(path).unwrap().into_rgba8()
}

fn stamp(path: &Path) -> Stamp {
    let meta = fs::metadata(path).unwrap();
    let modified = meta.modified().unwrap();
    let since = modified.duration_since(SystemTime::UNIX_EPOCH).unwrap();
    Stamp {
        len: meta.len(),
        modified_ns: since.as_nanos() as i64,
    }
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn set_mode(dir: &Path, mode: u32) {
    fs::set_permissions(dir, fs::Permissions::from_mode(mode)).unwrap();
}

/// Das Ergebnis ist das von `edits` auf dem jetzigen Original, mit gültigem Stempel.
fn assert_shows(output: &Output, entry: &Entry, edits: &Edits) {
    assert_eq!(output.path, entry.dir.join(EDITED_FILE));
    assert_eq!(output.stamp, stamp(&output.path));
    let original = pixels(&entry.original_path());
    let area = edits.crop.unwrap_or(PixelRect {
        x: 0,
        y: 0,
        w: original.width(),
        h: original.height(),
    });
    let plain = crop_imm(&original, area.x, area.y, area.w, area.h).to_image();
    let shown = pixels(&output.path);
    if edits.objects.is_empty() {
        assert!(shown == plain, "falsches Bild");
        return;
    }
    // Gezeichnetes muss aussehen wie beim ersten Speichern auf diesem Original.
    assert!(shown != plain, "Objekte fehlen");
    let (_tmp, store, fresh) = library();
    fs::copy(entry.original_path(), fresh.original_path()).unwrap();
    let fresh = save(&store, &fresh, edits).unwrap();
    assert!(shown == pixels(&fresh.shown_path()), "falsches Bild");
}

#[test]
fn edits_are_saved_and_loaded() {
    let (_tmp, store, entry) = library();
    assert_eq!(
        (&entry.edits, entry.shown_path()),
        (&None, entry.original_path())
    );
    assert_eq!(entry.stamp, stamp(&entry.original_path()));

    let edits = objects(Some(PixelRect {
        x: 10,
        y: 10,
        w: 50,
        h: 40,
    }));
    let saved = save(&store, &entry, &edits).unwrap();
    assert_eq!(saved.edits.as_ref(), Some(&edits));
    assert_eq!(saved.shown_path(), entry.dir.join(EDITED_FILE));
    assert_eq!(saved.stamp, stamp(&saved.shown_path()));
    assert_eq!(saved.file_size, saved.stamp.len);
    assert_eq!(saved.meta, entry.meta);

    let loaded = store.load().unwrap();
    assert_eq!(loaded.entries, [saved]);
    assert_eq!(
        names_in(&entry.dir),
        [EDITED_FILE, EDITS_FILE, "meta.json", "original.png"]
    );
}

#[test]
fn file_format_is_as_specified() {
    let (_tmp, store, entry) = library();
    let saved = save(&store, &entry, &crop(1, 2, 30, 40)).unwrap();
    let json: Value =
        serde_json::from_slice(&fs::read(entry.dir.join(EDITS_FILE)).unwrap()).unwrap();
    let stamp = |s: Stamp| serde_json::json!({"len": s.len, "modified_ns": s.modified_ns});
    assert_eq!(
        json,
        serde_json::json!({
            "version": 1,
            "crop": {"x": 1, "y": 2, "w": 30, "h": 40},
            "objects": [],
            "stamps": {"original": stamp(entry.stamp), "result": stamp(saved.stamp)},
        })
    );
}

#[test]
fn original_is_never_written() {
    let (_tmp, store, entry) = library();
    let state = || {
        let path = entry.original_path();
        (fs::read(&path).unwrap(), stamp(&path))
    };
    let before = state();
    for edits in [objects(None), crop(5, 5, 20, 20), Edits::default()] {
        let saved = save(&store, &entry, &edits).unwrap();
        output(&store, &saved).unwrap();
        assert_eq!(state(), before);
    }
}

#[test]
fn empty_edits_remove_both_files() {
    let (_tmp, store, entry) = library();
    let edited = save(&store, &entry, &crop(5, 5, 20, 20)).unwrap();
    let saved = save(&store, &edited, &Edits::default()).unwrap();
    assert_eq!(saved, entry);
    assert_eq!(names_in(&entry.dir), ["meta.json", "original.png"]);
    // Auch ein veralteter `Entry` führt zum Original.
    let result = output(&store, &edited).unwrap();
    assert_eq!(
        (result.path, result.stamp),
        (entry.original_path(), entry.stamp)
    );
    assert!(!result.crop_dropped);
    // Noch einmal ist kein Fehler.
    save(&store, &saved, &Edits::default()).unwrap();
}

#[test]
fn stale_entry_gets_the_state_on_disk() {
    let (_tmp, store, entry) = library();
    let edits = crop(5, 5, 20, 20);
    save(&store, &entry, &edits).unwrap();
    assert_shows(&output(&store, &entry).unwrap(), &entry, &edits);
}

#[test]
fn matching_result_is_not_written_again() {
    let (_tmp, store, entry) = library();
    let saved = save(&store, &entry, &crop(5, 5, 20, 20)).unwrap();
    set_mode(&entry.dir, 0o555);
    let result = output(&store, &saved);
    set_mode(&entry.dir, 0o755);
    assert_eq!(result.unwrap().stamp, saved.stamp);
}

#[test]
fn missing_or_foreign_result_is_rendered_again() {
    let (_tmp, store, entry) = library();
    let edits = objects(None);
    let saved = save(&store, &entry, &edits).unwrap();
    let edited = saved.shown_path();

    fs::remove_file(&edited).unwrap();
    // Ohne `edited.png` bleibt der Eintrag lesbar.
    let loaded = store.load().unwrap();
    assert!(loaded.broken.is_empty());
    assert_eq!(loaded.entries[0].edits.as_ref(), Some(&edits));
    assert_shows(&output(&store, &saved).unwrap(), &entry, &edits);

    fs::copy(entry.original_path(), &edited).unwrap();
    let result = output(&store, &saved).unwrap();
    assert_shows(&result, &entry, &edits);
    // Danach passen die Stempel wieder.
    assert_eq!(output(&store, &saved).unwrap().stamp, result.stamp);
}

/// Absturz zwischen den beiden Dateien: `edited.png` ist neu, `edits.json` nicht.
#[test]
fn result_follows_an_earlier_edits_file() {
    let (_tmp, store, entry) = library();
    let first = crop(5, 5, 20, 20);
    save(&store, &entry, &first).unwrap();
    let json = entry.dir.join(EDITS_FILE);
    let earlier = fs::read(&json).unwrap();
    let second = save(&store, &entry, &objects(None)).unwrap();
    fs::write(&json, earlier).unwrap();
    assert_shows(&output(&store, &second).unwrap(), &entry, &first);

    // Beim ersten Bearbeiten gibt es `edits.json` noch gar nicht.
    fs::remove_file(&json).unwrap();
    assert_eq!(output(&store, &second).unwrap().path, entry.original_path());
    let loaded = store.load().unwrap();
    assert_eq!(loaded.entries, [entry]);
}

#[test]
fn changed_original_keeps_a_fitting_crop() {
    let (_tmp, store, entry) = library();
    let edits = objects(crop(5, 5, 20, 20).crop);
    let saved = save(&store, &entry, &edits).unwrap();
    picture(60, 60, 200).save(entry.original_path()).unwrap();
    let result = output(&store, &saved).unwrap();
    assert!(!result.crop_dropped);
    assert_shows(&result, &entry, &edits);
}

#[test]
fn changed_original_limits_the_crop() {
    let (_tmp, store, entry) = library();
    let saved = save(&store, &entry, &crop(50, 50, 40, 25)).unwrap();
    // Danach sind es weniger als 10 Pixel, auch das bleibt.
    picture(55, 60, 200).save(entry.original_path()).unwrap();
    let result = output(&store, &saved).unwrap();
    assert!(!result.crop_dropped);
    assert_shows(&result, &entry, &crop(50, 50, 5, 10));
    let loaded = store.load().unwrap().entries;
    assert_eq!(loaded[0].edits, Some(crop(50, 50, 5, 10)));
}

#[test]
fn changed_original_can_drop_the_crop() {
    let (_tmp, store, entry) = library();
    let saved = save(&store, &entry, &objects(crop(70, 60, 20, 20).crop)).unwrap();
    picture(50, 50, 200).save(entry.original_path()).unwrap();
    let result = output(&store, &saved).unwrap();
    assert!(result.crop_dropped);
    assert_shows(&result, &entry, &objects(None));
    // Gemeldet wird es einmal, danach steht es so in `edits.json`.
    assert!(!output(&store, &saved).unwrap().crop_dropped);
    assert_eq!(store.load().unwrap().entries[0].edits, Some(objects(None)));
}

#[test]
fn dropping_the_only_edit_leaves_the_original() {
    let (_tmp, store, entry) = library();
    let edits = crop(70, 60, 20, 20);
    let saved = save(&store, &entry, &edits).unwrap();
    picture(50, 50, 200).save(entry.original_path()).unwrap();
    let result = output(&store, &saved).unwrap();
    assert!(result.crop_dropped);
    assert_eq!(result.path, entry.original_path());
    assert_eq!(result.stamp, stamp(&entry.original_path()));
    assert_eq!(names_in(&entry.dir), ["meta.json", "original.png"]);
}

/// Der Editor kennt noch den alten Zuschnitt, das Original ist schon kleiner.
#[test]
fn crop_dropped_while_saving_is_reported_by_the_next_output() {
    let old_crop = crop(70, 60, 20, 20);
    for (edits, left) in [
        (old_crop.clone(), None),
        (objects(old_crop.crop), Some(objects(None))),
    ] {
        let (_tmp, store, entry) = library();
        let saved = save(&store, &entry, &edits).unwrap();
        picture(50, 50, 200).save(entry.original_path()).unwrap();
        assert_eq!(save(&store, &saved, &edits).unwrap().edits, left);

        // Ein gescheitertes Speichern dazwischen verschluckt die Meldung nicht.
        drop(store.announce(&entry.id));
        let failed = output(&store, &saved);
        assert!(matches!(failed, Err(OutputError::Unsaved(_))), "{failed:?}");
        save(&store, &saved, &objects(None)).unwrap();
        assert!(output(&store, &saved).unwrap().crop_dropped);
        assert!(!output(&store, &saved).unwrap().crop_dropped);
    }
}

/// `edits.json` ist schon weg, `edited.png` lässt sich nicht löschen.
#[test]
fn dropped_crop_is_reported_after_a_partial_removal() {
    let (_tmp, store, entry) = library();
    let saved = save(&store, &entry, &crop(70, 60, 20, 20)).unwrap();
    picture(50, 50, 200).save(entry.original_path()).unwrap();
    let edited = saved.shown_path();
    fs::remove_file(&edited).unwrap();
    fs::create_dir(&edited).unwrap();
    assert!(output(&store, &saved).is_err());
    assert!(!entry.dir.join(EDITS_FILE).exists());
    fs::remove_dir(&edited).unwrap();

    let result = output(&store, &saved).unwrap();
    assert_eq!(result.path, entry.original_path());
    assert!(result.crop_dropped);
    assert!(!output(&store, &saved).unwrap().crop_dropped);
}

/// Alles auf einem Thread: Blockierte `output`, käme das Speichern nie an die Reihe.
#[test]
fn output_waits_for_the_announced_state() {
    let (_tmp, store, entry) = library();
    let saved = save(&store, &entry, &crop(5, 5, 20, 20)).unwrap();
    let ticket = store.announce(&entry.id);
    // Klone wissen voneinander.
    let other = store.clone();
    let mut waiting = Box::pin(other.output(&saved));
    assert!(waiting.as_mut().now_or_never().is_none());

    let newest = objects(None);
    store.save_edits(&saved, &newest, ticket).unwrap();
    assert_shows(&block_on(waiting).unwrap(), &entry, &newest);
}

#[test]
fn waiting_goes_on_when_a_newer_state_is_announced() {
    let (_tmp, store, entry) = library();
    let (first, second) = (crop(5, 5, 20, 20), crop(1, 1, 30, 30));
    let old = store.announce(&entry.id);
    let mut waiting = Box::pin(store.output(&entry));
    assert!(waiting.as_mut().now_or_never().is_none());
    let new = store.announce(&entry.id);
    store.save_edits(&entry, &first, old).unwrap();
    assert!(waiting.as_mut().now_or_never().is_none());
    store.save_edits(&entry, &second, new).unwrap();
    assert_shows(&block_on(waiting).unwrap(), &entry, &second);
}

#[test]
fn other_entries_do_not_wait() {
    let (_tmp, store, entry) = library();
    let _ticket = store.announce("anderer");
    assert!(store.output(&entry).now_or_never().unwrap().is_ok());
}

/// Ein abgelöstes Ticket überschreibt nichts Neueres und zählt nicht.
#[test]
fn superseded_ticket_does_not_count() {
    let (_tmp, store, entry) = library();
    let (old, new) = (store.announce(&entry.id), store.announce(&entry.id));
    let newest = crop(1, 1, 30, 30);
    let saved = store.save_edits(&entry, &newest, new).unwrap();
    let late = store.save_edits(&entry, &crop(5, 5, 20, 20), old).unwrap();
    assert_eq!(late, saved);
    assert_shows(&output(&store, &entry).unwrap(), &entry, &newest);

    // Ein fallen gelassenes altes Ticket lässt das neue gelten und umgekehrt.
    let (old, new) = (store.announce(&entry.id), store.announce(&entry.id));
    drop(old);
    assert!(store.output(&entry).now_or_never().is_none());
    drop(new);
    assert!(matches!(
        output(&store, &entry),
        Err(OutputError::Unsaved(_))
    ));
    let (old, new) = (store.announce(&entry.id), store.announce(&entry.id));
    drop(new);
    store.save_edits(&entry, &newest, old).unwrap();
    assert!(matches!(
        output(&store, &entry),
        Err(OutputError::Unsaved(_))
    ));
}

#[test]
fn failed_save_blocks_the_output_until_one_succeeds() {
    let (_tmp, store, entry) = library();
    let first = crop(5, 5, 20, 20);
    let saved = save(&store, &entry, &first).unwrap();
    let second = objects(None);

    set_mode(&entry.dir, 0o555);
    let failed = save(&store, &saved, &second);
    set_mode(&entry.dir, 0o755);
    let reason = failed.unwrap_err();
    for _ in 0..2 {
        match output(&store, &saved) {
            Err(OutputError::Unsaved(Some(cause))) => assert!(Arc::ptr_eq(&cause, &reason)),
            other => panic!("{other:?}"),
        }
    }
    // Auf der Platte gilt weiter der alte Stand.
    assert_eq!(store.load().unwrap().entries, std::slice::from_ref(&saved));

    save(&store, &saved, &second).unwrap();
    assert_shows(&output(&store, &saved).unwrap(), &entry, &second);
}

#[test]
fn giving_up_a_failed_state_puts_out_the_saved_one_again() {
    let (_tmp, store, entry) = library();
    let saved = save(&store, &entry, &crop(0, 0, 30, 20)).unwrap();
    drop(store.announce(&entry.id));
    assert!(matches!(
        output(&store, &entry),
        Err(OutputError::Unsaved(None))
    ));
    store.discard(&entry.id);
    assert_eq!(output(&store, &entry).unwrap().stamp, saved.stamp);

    // Was noch kommt, wird nicht verworfen.
    let ticket = store.announce(&entry.id);
    store.discard(&entry.id);
    assert!(store.output(&entry).now_or_never().is_none());
    store
        .save_edits(&entry, &crop(0, 0, 12, 12), ticket)
        .unwrap();
    store.discard(&entry.id);
    assert_eq!(
        pixels(&output(&store, &entry).unwrap().path).dimensions(),
        (12, 12)
    );
}

/// JSON kennt kein NaN; geschrieben machte es den Eintrag unlesbar.
#[test]
fn unreadable_numbers_are_not_saved() {
    let (_tmp, store, entry) = library();
    let mut edits = objects(None);
    edits.objects[0].shape = Shape::Rect {
        rect: Rect {
            x: f64::NAN,
            y: 0.,
            w: 1.,
            h: 1.,
        },
        line: 3.,
    };
    let failed = save(&store, &entry, &edits).unwrap_err();
    assert!(matches!(*failed, StoreError::Edits(_)), "{failed:?}");
    assert_eq!(store.load().unwrap().entries, [entry]);
}

#[test]
fn broken_and_newer_edits_are_reported_and_never_put_out() {
    let (tmp, store, entry) = library();
    let saved = save(&store, &entry, &crop(5, 5, 20, 20)).unwrap();
    let path = entry.dir.join(EDITS_FILE);
    // Eine neuere Version darf auch sonst ganz anders aussehen.
    for (content, newer) in [("{", false), ("{}", false), (r#"{"version":2}"#, true)] {
        fs::write(&path, content).unwrap();
        // Ohne das gescheiterte Speichern der vorigen Runde.
        let store = Store::open(tmp.path().join("library")).unwrap();
        let loaded = store.load().unwrap();
        assert!(loaded.entries.is_empty());
        let [(dir, reason)] = &loaded.broken[..] else {
            panic!("{:?}", loaded.broken);
        };
        assert_eq!(dir, &entry.dir);
        match reason {
            BrokenReason::InvalidEdits(_) => assert!(!newer),
            BrokenReason::NewerEdits => assert!(newer),
            other => panic!("{other:?}"),
        }
        let result = output(&store, &saved);
        assert!(matches!(result, Err(OutputError::Broken(_))), "{result:?}");
        for edits in [objects(None), Edits::default()] {
            assert!(save(&store, &saved, &edits).is_err());
            let result = output(&store, &saved);
            assert!(matches!(result, Err(OutputError::Unsaved(_))), "{result:?}");
            assert_eq!(fs::read(&path).unwrap(), content.as_bytes());
            assert_eq!(stamp(&saved.shown_path()), saved.stamp);
        }
    }
}

#[test]
fn deleted_or_moved_folder_stays_away() {
    let (tmp, store, entry) = library();
    let saved = save(&store, &entry, &crop(5, 5, 20, 20)).unwrap();
    let moved = tmp.path().join("woanders");
    fs::rename(&entry.dir, &moved).unwrap();
    let before = names_in(&moved);
    match output(&store, &saved) {
        Err(OutputError::Io(err)) => assert_eq!(err.kind(), io::ErrorKind::NotFound),
        other => panic!("{other:?}"),
    }
    for edits in [objects(None), Edits::default()] {
        assert!(save(&store, &saved, &edits).is_err());
        assert!(output(&store, &saved).is_err());
    }
    assert!(names_in(&tmp.path().join("library")).is_empty());
    assert_eq!(names_in(&moved), before);
}

/// Weder Weggeschnittenes noch Objektdaten stecken in der Datei.
#[test]
fn result_has_the_size_of_the_crop_and_no_text() {
    let (_tmp, store, entry) = library();
    let edits = objects(crop(10, 12, 33, 21).crop);
    let saved = save(&store, &entry, &edits).unwrap();
    assert_eq!(
        image::image_dimensions(saved.shown_path()).unwrap(),
        (33, 21)
    );

    let bytes = fs::read(saved.shown_path()).unwrap();
    let mut kinds = Vec::new();
    let mut rest = &bytes[8..];
    while !rest.is_empty() {
        let len = u32::from_be_bytes(rest[..4].try_into().unwrap()) as usize;
        kinds.push(String::from_utf8(rest[4..8].to_vec()).unwrap());
        rest = &rest[len + 12..];
    }
    kinds.dedup();
    assert_eq!(kinds, ["IHDR", "IDAT", "IEND"]);
}

/// Vorschaubild, Kopieren und Ziehen fragen zugleich, während gespeichert wird.
#[test]
fn parallel_outputs_and_saves_stay_consistent() {
    fn background<T: Send>(future: impl Future<Output = T> + Send) -> T {
        block_on(future)
    }
    let (_tmp, store, entry) = library();
    let newest = crop(1, 1, 40, 40);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                for _ in 0..30 {
                    background(store.output(&entry)).unwrap();
                }
            });
        }
        for i in 0..30 {
            // Auch die Neuberechnung soll sich mit dem Speichern überschneiden.
            fs::remove_file(entry.dir.join(EDITED_FILE)).ok();
            save(&store, &entry, &crop(1, 1, 10 + i, 10)).unwrap();
        }
        save(&store, &entry, &newest).unwrap();
        assert_shows(&output(&store, &entry).unwrap(), &entry, &newest);
    });
    assert_shows(&output(&store, &entry).unwrap(), &entry, &newest);
    assert_eq!(names_in(&entry.dir).len(), 4);
}

#[test]
fn thumbnail_follows_a_change() {
    let (tmp, store, entry) = library();
    let cache = tmp.path().join("cache");
    let thumb = |entry: &Entry| {
        let source = output(&store, entry).unwrap().path;
        load_thumbnail(&entry.id, &source, &cache).unwrap()
    };
    assert_eq!(thumb(&entry).dimensions(), (100, 80));
    for edits in [crop(0, 0, 30, 20), crop(0, 0, 20, 30)] {
        save(&store, &entry, &edits).unwrap();
        let crop = edits.crop.unwrap();
        assert_eq!(thumb(&entry).dimensions(), (crop.w, crop.h));
    }
    save(&store, &entry, &Edits::default()).unwrap();
    assert_eq!(thumb(&entry).dimensions(), (100, 80));
    // Auch eine ältere Quelle ist eine andere.
    picture(40, 40, 0).save(entry.original_path()).unwrap();
    File::open(entry.original_path())
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(5000))
        .unwrap();
    assert_eq!(thumb(&entry).dimensions(), (40, 40));
}
