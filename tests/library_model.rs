use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use chrono::{DateTime, Local, TimeZone};
use gpui::{AppContext as _, Entity, TestAppContext};
use image::RgbaImage;
use rustndrag::edit::{Edits, PixelRect};
use rustndrag::library::{
    CaptureMode, EDITED_FILE, EDITS_FILE, Entry, Meta, NewEntry, Store, StoreError,
};
use rustndrag::ui::language::{Language, set_language};
use rustndrag::ui::{Direction, Gone, LibraryEvent, LibraryModel};
use tempfile::TempDir;

fn at(secs: i64) -> DateTime<Local> {
    Local.timestamp_opt(1_700_000_000 + secs, 0).unwrap()
}

fn add(store: &Store, name: &str, secs: i64) -> Entry {
    store
        .add(NewEntry {
            image: RgbaImage::new(4, 3),
            meta: Meta {
                version: 1,
                name: name.to_string(),
                captured_at: at(secs),
                mode: CaptureMode::Region,
                app_name: None,
                window_title: None,
                width: 4,
                height: 3,
                scale: 1.0,
                extra: Default::default(),
            },
        })
        .unwrap()
}

struct Fixture {
    _dir: TempDir,
    store: Store,
    model: Entity<LibraryModel>,
}

/// Library mit den Einträgen `names`, der letzte ist der neueste und steht vorn.
/// Gelöscht wird endgültig im Temp-Ordner, nie in den Papierkorb.
fn library(names: &[&str], cx: &mut TestAppContext) -> Fixture {
    library_with_delete(names, cx, |entry| {
        std::fs::remove_dir_all(&entry.dir).map_err(|source| StoreError::Io {
            path: entry.dir.clone(),
            source,
        })
    })
}

fn library_with_delete(
    names: &[&str],
    cx: &mut TestAppContext,
    delete: impl Fn(&Entry) -> Result<(), StoreError> + Send + Sync + 'static,
) -> Fixture {
    set_language(Language::German);
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().to_path_buf()).unwrap();
    for (index, name) in names.iter().enumerate() {
        add(&store, name, index as i64);
    }
    let loaded = store.load().unwrap();
    let model = cx.new(|_| LibraryModel::new(Some(store.clone())));
    model.update(cx, |model, cx| {
        model.set_delete(delete);
        model.loaded(loaded, cx);
    });
    Fixture {
        _dir: dir,
        store,
        model,
    }
}

impl Fixture {
    fn visible(&self, cx: &TestAppContext) -> Vec<String> {
        self.model.read_with(cx, |model, _| {
            model
                .visible()
                .iter()
                .map(|&index| model.entries()[index].meta.name.clone())
                .collect()
        })
    }

    fn selected(&self, cx: &TestAppContext) -> Vec<String> {
        self.model.read_with(cx, |model, _| {
            model
                .selected()
                .iter()
                .map(|entry| entry.meta.name.clone())
                .collect()
        })
    }

    fn select(&self, name: &str, extend: bool, cx: &mut TestAppContext) {
        self.model.update(cx, |model, cx| {
            let entry = model.entries().iter().find(|e| e.meta.name == name);
            let id = entry.unwrap().id.clone();
            model.select(&id, extend, cx);
        });
    }

    fn search(&self, query: &str, cx: &mut TestAppContext) {
        self.model
            .update(cx, |model, cx| model.set_query(query.to_string(), cx));
    }

    fn delete_selected(&self, cx: &mut TestAppContext) {
        self.model
            .update(cx, |model, cx| model.delete_selected(cx))
            .unwrap();
        cx.run_until_parked();
    }

    fn errors(&self, cx: &TestAppContext) -> Vec<String> {
        self.model.read_with(cx, |model, _| {
            model.errors().iter().map(|e| e.to_string()).collect()
        })
    }

    fn names_on_disk(&self) -> HashSet<String> {
        let entries = self.store.load().unwrap().entries;
        entries.into_iter().map(|e| e.meta.name).collect()
    }
}

#[gpui::test]
fn new_capture_is_first_and_selected(cx: &mut TestAppContext) {
    let library = library(&["alt", "neuer"], cx);
    library.select("alt", false, cx);
    let entry = add(&library.store, "aufnahme", 100);
    library.model.update(cx, |model, cx| model.added(entry, cx));
    assert_eq!(library.visible(cx), ["aufnahme", "neuer", "alt"]);
    assert_eq!(library.selected(cx), ["aufnahme"]);
}

#[gpui::test]
fn new_capture_clears_a_search_that_hides_it(cx: &mut TestAppContext) {
    let library = library(&["xyz", "abc"], cx);
    library.search("xyz", cx);
    assert_eq!(library.visible(cx), ["xyz"]);
    let entry = add(&library.store, "aufnahme", 100);
    library.model.update(cx, |model, cx| model.added(entry, cx));
    assert_eq!(
        library.model.read_with(cx, |m, _| m.query().to_string()),
        ""
    );
    assert_eq!(library.visible(cx), ["aufnahme", "abc", "xyz"]);
}

#[gpui::test]
fn selection_drops_hidden_entries(cx: &mut TestAppContext) {
    let library = library(&["karte", "hotel", "hotel 2"], cx);
    library.select("karte", false, cx);
    library.select("hotel", true, cx);
    assert_eq!(library.selected(cx), ["hotel", "karte"]);
    library.search("hotel", cx);
    assert_eq!(library.selected(cx), ["hotel"]);

    library.delete_selected(cx);
    library.search("", cx);
    assert_eq!(library.visible(cx), ["hotel 2", "karte"]);
    let expected = ["hotel 2", "karte"].map(String::from);
    assert_eq!(library.names_on_disk(), HashSet::from(expected));
}

#[gpui::test]
fn failed_rename_keeps_old_name(cx: &mut TestAppContext) {
    let library = library(&["karte"], cx);
    library.select("karte", false, cx);
    let result = library
        .model
        .update(cx, |model, cx| model.rename_selected("  ", cx));
    assert!(matches!(result, Err(StoreError::EmptyName)));
    cx.run_until_parked();
    assert_eq!(library.visible(cx), ["karte"]);
    assert_eq!(
        library.names_on_disk(),
        HashSet::from(["karte".to_string()])
    );
}

#[gpui::test]
fn failed_deletion_keeps_the_entry_and_reports_why(cx: &mut TestAppContext) {
    let library = library_with_delete(&["a", "b", "c", "d"], cx, |entry| {
        if entry.meta.name == "c" {
            return Err(StoreError::Io {
                path: entry.dir.clone(),
                source: std::io::ErrorKind::PermissionDenied.into(),
            });
        }
        std::fs::remove_dir_all(&entry.dir).unwrap();
        Ok(())
    });
    library.select("d", false, cx);
    library.select("c", true, cx);
    library.select("b", true, cx);
    library.delete_selected(cx);

    assert_eq!(library.visible(cx), ["c", "a"]);
    let expected = ["a", "c"].map(String::from);
    assert_eq!(library.names_on_disk(), HashSet::from(expected));
    let errors = library.errors(cx);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        errors[0].starts_with("„c“ konnte nicht gelöscht werden: Zugriff verweigert"),
        "{errors:?}"
    );
}

#[gpui::test]
fn deleting_selects_a_neighbour(cx: &mut TestAppContext) {
    let library = library(&["a", "b", "c", "d"], cx);
    // Mitte: der nächste Eintrag rückt nach.
    library.select("c", false, cx);
    library.delete_selected(cx);
    assert_eq!(library.visible(cx), ["d", "b", "a"]);
    assert_eq!(library.selected(cx), ["b"]);
    // Ende: der vorherige.
    library.select("a", false, cx);
    library.delete_selected(cx);
    assert_eq!(library.selected(cx), ["b"]);
    // Mehrere bis auf keinen.
    library.select("d", true, cx);
    library.delete_selected(cx);
    assert!(library.visible(cx).is_empty());
    assert!(library.selected(cx).is_empty());
}

/// Sammelt, was als gelöscht gemeldet wird: Name, alte Stelle, ob ausgewählt.
type Reported = Rc<RefCell<Vec<Vec<(String, usize, bool)>>>>;

fn reported(library: &Fixture, cx: &mut TestAppContext) -> Reported {
    let reported = Reported::default();
    let seen = reported.clone();
    cx.update(|cx| {
        cx.subscribe(&library.model, move |_, event, _| {
            if let LibraryEvent::Deleted(gone) = event {
                let name = |gone: &Gone| gone.entry.meta.name.clone();
                let gone = gone.iter().map(|g| (name(g), g.position, g.selected));
                seen.borrow_mut().push(gone.collect());
            }
        })
        .detach();
    });
    reported
}

#[gpui::test]
fn deleting_reports_the_old_positions(cx: &mut TestAppContext) {
    // Der letzte steht vorn.
    let library = library(&["e", "d", "c", "b", "a"], cx);
    let reported = reported(&library, cx);
    library.select("d", false, cx);
    library.select("b", true, cx);
    library.delete_selected(cx);
    let expected = vec![("b".to_string(), 1, true), ("d".to_string(), 3, true)];
    assert_eq!(*reported.borrow(), [expected]);
}

#[gpui::test]
fn a_failed_deletion_is_not_reported(cx: &mut TestAppContext) {
    let library = library_with_delete(&["d", "c", "b", "a"], cx, |entry| {
        match entry.meta.name.as_str() {
            "b" => Ok(()),
            _ => Err(StoreError::EmptyName),
        }
    });
    let reported = reported(&library, cx);
    library.select("d", false, cx);
    library.delete_selected(cx);
    assert!(reported.borrow().is_empty());
    library.select("b", true, cx);
    library.delete_selected(cx);
    assert_eq!(*reported.borrow(), [vec![("b".to_string(), 1, true)]]);
}

#[gpui::test]
fn deleting_outside_the_hits_is_not_reported(cx: &mut TestAppContext) {
    let library = library(&["c", "b", "a"], cx);
    let reported = reported(&library, cx);
    library.select("b", false, cx);
    library.model.update(cx, |model, cx| {
        model.delete_selected(cx).unwrap();
        model.set_query("a".to_string(), cx);
    });
    cx.run_until_parked();
    assert_eq!(library.visible(cx), ["a"]);
    assert!(reported.borrow().is_empty());
}

#[gpui::test]
fn selection_changed_during_deletion_is_kept(cx: &mut TestAppContext) {
    let library = library(&["a", "b", "c"], cx);
    library.select("c", false, cx);
    library
        .model
        .update(cx, |model, cx| model.delete_selected(cx))
        .unwrap();
    library.select("a", false, cx);
    cx.run_until_parked();
    assert_eq!(library.visible(cx), ["b", "a"]);
    assert_eq!(library.selected(cx), ["a"]);
}

/// Was während des Löschens noch ausgewählt ist, ersetzt der Nachbar nicht.
#[gpui::test]
fn deletion_keeps_what_else_is_selected(cx: &mut TestAppContext) {
    let library = library(&["a", "b", "c", "d"], cx);
    library.select("d", false, cx);
    library
        .model
        .update(cx, |model, cx| model.delete_selected(cx))
        .unwrap();
    library.select("a", true, cx);
    library.select("b", true, cx);
    cx.run_until_parked();
    assert_eq!(library.visible(cx), ["c", "b", "a"]);
    assert_eq!(library.selected(cx), ["b", "a"]);
}

/// Ein laufendes Laden kann die neue Aufnahme schon gefunden haben.
#[gpui::test]
fn capture_already_loaded_appears_once(cx: &mut TestAppContext) {
    let library = library(&["a"], cx);
    let fresh = add(&library.store, "neu", 50);
    let loaded = library.store.load().unwrap();
    library.model.update(cx, |model, cx| {
        model.loaded(loaded, cx);
        model.added(fresh, cx);
    });
    assert_eq!(library.visible(cx), ["neu", "a"]);
    assert_eq!(library.selected(cx), ["neu"]);
}

/// Ein vor dem Löschen gelesener Stand bringt den Eintrag nicht zurück.
#[gpui::test]
fn deletion_during_loading_stays_deleted(cx: &mut TestAppContext) {
    let library = library(&["a", "b"], cx);
    let stale = library.store.load().unwrap();
    library
        .model
        .update(cx, |model, cx| model.begin_loading(cx));
    library.select("b", false, cx);
    library.delete_selected(cx);
    let fresh = add(&library.store, "neu", 50);
    library.model.update(cx, |model, cx| {
        model.added(fresh, cx);
        model.loaded(stale, cx);
    });
    assert_eq!(library.visible(cx), ["neu", "a"]);
    assert_eq!(library.selected(cx), ["neu"]);
}

#[gpui::test]
fn rename_is_written_and_shown(cx: &mut TestAppContext) {
    let library = library(&["karte"], cx);
    library.select("karte", false, cx);
    library
        .model
        .update(cx, |model, cx| {
            model.rename_selected("erst", cx)?;
            model.rename_selected(" Plan ", cx)
        })
        .unwrap();
    cx.run_until_parked();
    assert_eq!(library.visible(cx), ["Plan"]);
    assert_eq!(library.selected(cx), ["Plan"]);
    assert_eq!(library.names_on_disk(), HashSet::from(["Plan".to_string()]));
}

#[gpui::test]
fn search_uses_the_new_name_after_renaming(cx: &mut TestAppContext) {
    let library = library(&["a", "b"], cx);
    library.select("a", false, cx);
    library
        .model
        .update(cx, |model, cx| model.rename_selected("Rechnung", cx))
        .unwrap();
    cx.run_until_parked();

    library.search("rechn", cx);
    assert_eq!(library.visible(cx), ["Rechnung"]);
    library.search("a", cx);
    assert!(library.visible(cx).is_empty());
}

#[gpui::test]
fn rename_that_cannot_be_written_keeps_the_old_name(cx: &mut TestAppContext) {
    let library = library(&["karte"], cx);
    library.select("karte", false, cx);
    let dir = library
        .model
        .read_with(cx, |model, _| model.entries()[0].dir.clone());
    std::fs::remove_dir_all(dir).unwrap();
    library
        .model
        .update(cx, |model, cx| model.rename_selected("Plan", cx))
        .unwrap();
    cx.run_until_parked();
    assert_eq!(library.visible(cx), ["karte"]);
    let errors = library.errors(cx);
    assert!(
        errors[0].starts_with("Umbenennen fehlgeschlagen: Datei oder Ordner nicht gefunden"),
        "{errors:?}"
    );
}

#[gpui::test]
fn arrows_move_through_the_grid(cx: &mut TestAppContext) {
    // Anzeige in zwei Spalten: e d / c b / a
    let library = library(&["a", "b", "c", "d", "e"], cx);
    let mut press = |direction, expected: &str| {
        library
            .model
            .update(cx, |model, cx| model.move_selection(direction, 2, cx));
        assert_eq!(library.selected(cx), [expected], "{direction:?}");
    };
    press(Direction::Down, "e");
    press(Direction::Up, "e");
    press(Direction::Left, "e");
    press(Direction::Right, "d");
    press(Direction::Down, "b");
    // Unter „b“ liegt nichts mehr, der Schritt endet auf dem letzten Bild.
    press(Direction::Down, "a");
    press(Direction::Down, "a");
    press(Direction::Right, "a");
    press(Direction::Up, "c");
}

#[gpui::test]
fn extending_toggles_an_entry(cx: &mut TestAppContext) {
    let library = library(&["a", "b", "c"], cx);
    library.select("a", false, cx);
    library.select("c", true, cx);
    assert_eq!(library.selected(cx), ["c", "a"]);
    library.select("a", true, cx);
    assert_eq!(library.selected(cx), ["c"]);
    library.select("b", false, cx);
    assert_eq!(library.selected(cx), ["b"]);
}

fn crop(w: u32, h: u32) -> Edits {
    Edits {
        crop: Some(PixelRect { x: 0, y: 0, w, h }),
        objects: vec![],
    }
}

impl Fixture {
    fn entry(&self, name: &str, cx: &TestAppContext) -> Entry {
        self.model.read_with(cx, |model, _| {
            let entry = model.entries().iter().find(|e| e.meta.name == name);
            entry.unwrap().clone()
        })
    }

    fn save(&self, id: &str, edits: Edits, cx: &mut TestAppContext) {
        self.model
            .update(cx, |model, cx| model.save_edits(id, edits, cx));
    }

    fn pending(&self, id: &str, cx: &TestAppContext) -> bool {
        self.model.read_with(cx, |model, _| model.edits_pending(id))
    }

    fn edits_error(&self, id: &str, cx: &TestAppContext) -> Option<String> {
        self.model
            .read_with(cx, |model, _| model.edits_error(id).map(|e| e.to_string()))
    }

    /// Ab jetzt die Ids aus `EditsChanged`.
    fn watch_edits(&self, cx: &mut TestAppContext) -> Rc<RefCell<Vec<String>>> {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let events = seen.clone();
        cx.update(|cx| {
            cx.subscribe(&self.model, move |_, event, _| {
                if let LibraryEvent::EditsChanged(id) = event {
                    events.borrow_mut().push(id.clone());
                }
            })
            .detach()
        });
        seen
    }
}

#[gpui::test]
fn saved_edits_change_the_entry_and_its_size(cx: &mut TestAppContext) {
    let library = library(&["a", "b"], cx);
    let before = library.entry("a", cx);
    let events = library.watch_edits(cx);
    library.save(&before.id, crop(2, 2), cx);
    assert!(library.pending(&before.id, cx));
    assert!(events.borrow().is_empty());
    cx.run_until_parked();

    assert!(!library.pending(&before.id, cx));
    assert_eq!(*events.borrow(), [before.id.as_str()]);
    let after = library.entry("a", cx);
    assert_eq!(after.edits, Some(crop(2, 2)));
    assert_ne!(after.stamp, before.stamp);
    let size = std::fs::metadata(before.dir.join(EDITED_FILE)).unwrap();
    assert_eq!(after.file_size, size.len());
    assert_eq!(
        library
            .store
            .load()
            .unwrap()
            .entries
            .iter()
            .find(|e| e.id == after.id),
        Some(&after)
    );

    library.save(&before.id, Edits::default(), cx);
    cx.run_until_parked();
    assert_eq!(library.entry("a", cx), before);
    assert_eq!(library.edits_error(&before.id, cx), None);
}

/// Der gespeicherte Zuschnitt kann kleiner sein als der verlangte.
#[gpui::test]
fn entry_takes_the_crop_that_was_really_saved(cx: &mut TestAppContext) {
    let library = library(&["a"], cx);
    let id = library.entry("a", cx).id;
    library.save(&id, crop(2, 90), cx);
    cx.run_until_parked();
    assert_eq!(library.entry("a", cx).edits, Some(crop(2, 3)));
}

#[gpui::test]
fn only_the_newest_waiting_edits_are_written(cx: &mut TestAppContext) {
    let library = library(&["a"], cx);
    let id = library.entry("a", cx).id;
    let events = library.watch_edits(cx);
    for w in 1..=3 {
        library.save(&id, crop(w, 1), cx);
    }
    cx.run_until_parked();
    assert_eq!(library.entry("a", cx).edits, Some(crop(3, 1)));
    assert_eq!(events.borrow().len(), 1);
    assert!(!library.pending(&id, cx));
}

#[gpui::test]
fn failed_save_says_why_until_one_succeeds(cx: &mut TestAppContext) {
    let library = library(&["a"], cx);
    let before = library.entry("a", cx);
    let events = library.watch_edits(cx);
    let broken = before.dir.join(EDITS_FILE);
    std::fs::write(&broken, "{").unwrap();
    library.save(&before.id, crop(2, 2), cx);
    cx.run_until_parked();
    assert_eq!(
        library.edits_error(&before.id, cx).as_deref(),
        Some("Speichern fehlgeschlagen: edits.json ist ungültig (Zeile 1, Spalte 1)")
    );
    assert!(!library.pending(&before.id, cx));
    assert_eq!(events.borrow().len(), 1);
    assert_eq!(library.entry("a", cx), before);
    assert_eq!(library.errors(cx), [""; 0], "steht im Editor");

    std::fs::remove_file(broken).unwrap();
    library.save(&before.id, crop(2, 2), cx);
    cx.run_until_parked();
    assert_eq!(library.edits_error(&before.id, cx), None);
    assert_eq!(library.entry("a", cx).edits, Some(crop(2, 2)));
}

#[gpui::test]
fn discarding_a_failed_state_leaves_the_saved_one(cx: &mut TestAppContext) {
    let library = library(&["a"], cx);
    let id = library.entry("a", cx).id;
    library.save(&id, crop(2, 2), cx);
    cx.run_until_parked();
    let saved = library.entry("a", cx);
    let path = saved.dir.join(EDITS_FILE);
    let on_disk = std::fs::read(&path).unwrap();
    std::fs::write(&path, "{").unwrap();
    library.save(&id, crop(1, 1), cx);
    cx.run_until_parked();
    std::fs::write(&path, on_disk).unwrap();
    assert!(library.edits_error(&id, cx).is_some());

    let events = library.watch_edits(cx);
    let discard = |cx: &mut TestAppContext| {
        library
            .model
            .update(cx, |model, cx| model.discard_edits(&id, cx));
        cx.run_until_parked();
    };
    discard(cx);
    assert_eq!(library.edits_error(&id, cx), None);
    assert_eq!(*events.borrow(), [id.as_str()]);
    assert_eq!(library.entry("a", cx), saved);
    let output = futures::executor::block_on(library.store.output(&saved)).unwrap();
    assert_eq!(output.stamp, saved.stamp);

    // Ohne gescheiterten Stand gibt es nichts zu verwerfen, auch beim Speichern nicht.
    library.save(&id, crop(3, 2), cx);
    discard(cx);
    assert_eq!(library.entry("a", cx).edits, Some(crop(3, 2)));
    assert_eq!(events.borrow().len(), 2);

    // Ein neuer Stand ist unterwegs, erst der entscheidet über den alten Fehler.
    let on_disk = std::fs::read(&path).unwrap();
    std::fs::write(&path, "{").unwrap();
    library.save(&id, crop(1, 1), cx);
    cx.run_until_parked();
    std::fs::write(&path, on_disk).unwrap();
    library.save(&id, crop(4, 2), cx);
    library
        .model
        .update(cx, |model, cx| model.discard_edits(&id, cx));
    assert!(library.edits_error(&id, cx).is_some());
    cx.run_until_parked();
    assert_eq!(library.edits_error(&id, cx), None);
    assert_eq!(library.entry("a", cx).edits, Some(crop(4, 2)));
}

#[gpui::test(iterations = 10)]
fn renaming_and_editing_at_once_keep_each_other(cx: &mut TestAppContext) {
    for rename_first in [true, false] {
        let library = library(&["a"], cx);
        let id = library.entry("a", cx).id;
        library.select("a", false, cx);
        library.model.update(cx, |model, cx| {
            if rename_first {
                model.rename_selected("Plan", cx).unwrap();
                model.save_edits(&id, crop(2, 2), cx);
            } else {
                model.save_edits(&id, crop(2, 2), cx);
                model.rename_selected("Plan", cx).unwrap();
            }
        });
        cx.run_until_parked();
        let entry = library.entry("Plan", cx);
        assert_eq!(entry.edits, Some(crop(2, 2)));
        assert_eq!(library.store.load().unwrap().entries, [entry]);
        assert_eq!(library.visible(cx), ["Plan"]);
    }
}

#[gpui::test(iterations = 10)]
fn deleting_waits_for_the_save_and_ends_all_writing(cx: &mut TestAppContext) {
    let library = library_with_delete(&["a"], cx, |entry| {
        assert!(entry.dir.join(EDITS_FILE).is_file(), "zu früh gelöscht");
        std::fs::remove_dir_all(&entry.dir).unwrap();
        Ok(())
    });
    let entry = library.entry("a", cx);
    library.select("a", false, cx);
    library.model.update(cx, |model, cx| {
        model.save_edits(&entry.id, crop(2, 2), cx);
        model.delete_selected(cx).unwrap();
        // Das Löschen könnte noch scheitern, deshalb zählt auch dieser Stand.
        model.save_edits(&entry.id, crop(1, 1), cx);
    });
    cx.run_until_parked();
    assert!(library.visible(cx).is_empty());
    assert!(!entry.dir.exists());

    let events = library.watch_edits(cx);
    library.save(&entry.id, crop(1, 1), cx);
    cx.run_until_parked();
    assert!(!entry.dir.exists());
    assert!(events.borrow().is_empty());
    assert!(!library.pending(&entry.id, cx));
    assert_eq!(library.edits_error(&entry.id, cx), None);
    assert_eq!(library.errors(cx), [""; 0]);
}

#[gpui::test]
fn edits_made_during_a_failing_deletion_are_kept(cx: &mut TestAppContext) {
    let library = library_with_delete(&["a"], cx, |_| Err(StoreError::EmptyName));
    let id = library.entry("a", cx).id;
    library.select("a", false, cx);
    library.model.update(cx, |model, cx| {
        model.delete_selected(cx).unwrap();
        model.save_edits(&id, crop(2, 2), cx);
    });
    cx.run_until_parked();
    let entry = library.entry("a", cx);
    assert_eq!(entry.edits, Some(crop(2, 2)));
    assert_eq!(library.store.load().unwrap().entries, [entry]);
}
