//! Übergabe an das System beim Herausziehen. Was `TestWindow` davon festhält,
//! ist außerhalb von GPUI nicht lesbar, deshalb wird hier `drag_payload` geprüft.

use std::io;
use std::sync::{Arc, mpsc};

use chrono::{Local, TimeZone as _};
use gpui::{
    ExternalDragPayload, Modifiers, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext,
    point,
};
use image::RgbaImage;
use tempfile::TempDir;

use super::*;
use crate::capture::{CaptureBackend, CaptureError, DisplayInfo, WindowInfo};
use crate::edit::{Edits, PixelRect};
use crate::hotkeys::{Hotkeys, NoRegistrar};
use crate::library::{CaptureMode, Meta, NewEntry, OutputError, Store, StoreError, Ticket};
use crate::settings::Settings;
use crate::ui::Paths;

pub(in crate::ui) struct NoCapture;

impl CaptureBackend for NoCapture {
    fn has_permission(&self) -> bool {
        false
    }
    fn request_permission(&self) {}
    fn displays(&self) -> Result<Vec<DisplayInfo>, CaptureError> {
        Err(CaptureError::PermissionMissing)
    }
    fn display_under_cursor(&self) -> Result<u32, CaptureError> {
        Err(CaptureError::PermissionMissing)
    }
    fn capture_display(&self, _: u32, _: bool) -> Result<RgbaImage, CaptureError> {
        Err(CaptureError::PermissionMissing)
    }
    fn windows(&self) -> Result<Vec<WindowInfo>, CaptureError> {
        Err(CaptureError::PermissionMissing)
    }
    fn capture_window(&self, _: u32, _: bool, _: bool) -> Result<RgbaImage, CaptureError> {
        Err(CaptureError::PermissionMissing)
    }
}

/// Der Zustand ohne Fenster, mit den Einträgen `names`; der letzte ist der neueste
/// und steht vorn.
pub(in crate::ui) fn start(names: &[&str], cx: &mut TestAppContext) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::resolve(Some(dir.path().into())).unwrap();
    let store = Store::open(paths.library.clone()).unwrap();
    for (index, name) in names.iter().enumerate() {
        store
            .add(NewEntry {
                image: RgbaImage::new(8, 6),
                meta: Meta {
                    version: 1,
                    name: name.to_string(),
                    captured_at: Local.timestamp_opt(index as i64, 0).unwrap(),
                    mode: CaptureMode::Region,
                    app_name: None,
                    window_title: None,
                    width: 8,
                    height: 6,
                    scale: 1.,
                    extra: Default::default(),
                },
            })
            .unwrap();
    }
    cx.update(|cx| {
        crate::ui::theme::init(cx);
        AppState::init(
            paths,
            Ok(store),
            Settings::default(),
            Arc::new(NoCapture),
            Hotkeys::new(Box::new(NoRegistrar)),
            cx,
        );
        AppState::set_mouse_pressed(|| true, cx);
        AppState::model(cx).update(cx, |model, _| {
            // Endgültig im Temp-Ordner, nie in den echten Papierkorb.
            model.set_delete(|entry| {
                std::fs::remove_dir_all(&entry.dir).map_err(|source| StoreError::Io {
                    path: entry.dir.clone(),
                    source,
                })
            });
        });
        AppState::load_library(cx);
    });
    cx.run_until_parked();
    dir
}

/// Ein Raster mit den Einträgen `names`.
fn grid<'a>(
    names: &[&str],
    cx: &'a mut TestAppContext,
) -> (TempDir, Entity<Grid>, &'a mut VisualTestContext) {
    let dir = start(names, cx);
    let (grid, cx) = cx.add_window_view(|window, cx| {
        let model = AppState::model(cx);
        Grid::new(model, 180., window, cx)
    });
    cx.run_until_parked();
    (dir, grid, cx)
}

fn start_drag(cell: &'static str, cx: &mut VisualTestContext) {
    let from = cx.debug_bounds(cell).unwrap().center();
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    let to = from + point(px(20.), px(5.));
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
}

fn leave_window(cx: &mut VisualTestContext) {
    let outside = point(px(-5.), px(50.));
    cx.simulate_mouse_move(outside, MouseButton::Left, Modifiers::none());
}

fn end_drag(cx: &mut VisualTestContext) {
    cx.simulate_mouse_up(point(px(5.), px(5.)), MouseButton::Left, Modifiers::none());
}

fn errors(cx: &mut VisualTestContext) -> Vec<String> {
    cx.update(|_, cx| {
        let model = AppState::model(cx);
        let errors = model.read(cx).errors();
        errors.iter().map(|error| error.to_string()).collect()
    })
}

/// Namen, deren alphabetische Reihenfolge nicht die der Anzeige ist.
#[gpui::test]
fn files_are_handed_over_in_display_order(cx: &mut TestAppContext) {
    let (_dir, grid, cx) = grid(&["b", "c", "a"], cx);
    let model = grid.read_with(cx, |grid, _| grid.model.clone());
    model.update(cx, |model, cx| model.select_all(cx));
    start_drag("cell-c", cx);
    let payload = grid
        .update_in(cx, |grid, window, cx| {
            handout::drag_payload(grid, window, cx)
        })
        .expect("nichts zu übergeben");
    let ExternalDragPayload::Files(files) = payload;
    let names: Vec<_> = files
        .entries()
        .iter()
        .map(|(path, is_dir)| {
            assert!(path.is_absolute() && path.is_file() && !is_dir, "{path:?}");
            path.file_name().unwrap().to_str().unwrap()
        })
        .collect();
    assert_eq!(names, ["a.png", "c.png", "b.png"]);
}

#[gpui::test]
fn leaving_the_window_takes_the_files_once(cx: &mut TestAppContext) {
    let (_dir, grid, cx) = grid(&["a"], cx);
    start_drag("cell-a", cx);
    assert!(grid.read_with(cx, |grid, _| grid.drag_out.files.is_some()));
    leave_window(cx);
    assert!(grid.read_with(cx, |grid, _| grid.drag_out.files.is_none()));
    assert_eq!(errors(cx), [""; 0]);
}

#[gpui::test]
fn files_that_are_too_late_end_the_drag_and_are_reported_once(cx: &mut TestAppContext) {
    let (_dir, grid, cx) = grid(&["a"], cx);
    start_drag("cell-a", cx);
    // Der Sender lebt weiter, liefert aber nichts.
    let (_sender, receiver) = mpsc::channel();
    let drag = grid.update(cx, |grid, _| {
        grid.drag_out.files = Some(receiver);
        grid.drag_out.number
    });
    leave_window(cx);
    assert!(!cx.update(|_, cx| cx.has_active_drag()));
    assert_eq!(errors(cx), [strings::drag_timeout()]);

    let late = OutputError::Io(io::ErrorKind::NotFound.into());
    grid.update_in(cx, |grid, window, cx| {
        handout::drag_failed(grid, drag, "a", &late, window, cx)
    });
    assert_eq!(errors(cx), [strings::drag_timeout()]);
}

#[gpui::test]
fn late_failure_of_an_old_drag_leaves_the_new_one_alone(cx: &mut TestAppContext) {
    let (_dir, grid, cx) = grid(&["a", "b"], cx);
    start_drag("cell-a", cx);
    let old = grid.read_with(cx, |grid, _| grid.drag_out.number);
    end_drag(cx);
    start_drag("cell-b", cx);

    let late = OutputError::Io(io::ErrorKind::NotFound.into());
    grid.update_in(cx, |grid, window, cx| {
        handout::drag_failed(grid, old, "a", &late, window, cx)
    });
    assert!(cx.update(|_, cx| cx.has_active_drag()));
    assert_eq!(errors(cx), [strings::drag_failed("a", &late)]);

    let current = grid.read_with(cx, |grid, _| grid.drag_out.number);
    grid.update_in(cx, |grid, window, cx| {
        handout::drag_failed(grid, current, "b", &late, window, cx)
    });
    assert!(!cx.update(|_, cx| cx.has_active_drag()));
}

#[gpui::test]
fn every_drag_that_was_too_late_is_reported_once(cx: &mut TestAppContext) {
    let (_dir, grid, cx) = grid(&["a"], cx);
    let mut senders = Vec::new();
    let mut drags = Vec::new();
    for _ in 0..2 {
        start_drag("cell-a", cx);
        let (sender, receiver) = mpsc::channel();
        senders.push(sender);
        drags.push(grid.update(cx, |grid, _| {
            grid.drag_out.files = Some(receiver);
            grid.drag_out.number
        }));
        leave_window(cx);
        end_drag(cx);
    }
    let late = OutputError::Io(io::ErrorKind::NotFound.into());
    for drag in drags {
        grid.update_in(cx, |grid, window, cx| {
            handout::drag_failed(grid, drag, "a", &late, window, cx)
        });
    }
    assert_eq!(errors(cx), vec![strings::drag_timeout(); 2]);
}

/// Der UI-Thread wartete, das Loslassen ist noch nicht angekommen.
#[gpui::test]
fn files_ready_after_the_release_start_no_drag(cx: &mut TestAppContext) {
    let (_dir, grid, cx) = grid(&["a"], cx);
    for (pressed, messages) in [(true, 0), (false, 1)] {
        let is_pressed: fn() -> bool = if pressed { || true } else { || false };
        cx.update(|_, cx| AppState::set_mouse_pressed(is_pressed, cx));
        start_drag("cell-a", cx);
        let (sender, receiver) = mpsc::channel();
        grid.update(cx, |grid, _| grid.drag_out.files = Some(receiver));
        let late = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(50));
            sender.send(Ok(vec!["/a.png".into()])).unwrap();
        });
        let payload = grid.update_in(cx, |grid, window, cx| {
            handout::drag_payload(grid, window, cx)
        });
        late.join().unwrap();
        assert_eq!(payload.is_some(), pressed);
        assert_eq!(cx.update(|_, cx| cx.has_active_drag()), pressed);
        assert_eq!(errors(cx), vec![strings::drag_timeout(); messages]);
        end_drag(cx);
    }
}

/// Die Bewegung stand noch in der Warteschlange, als schon losgelassen war.
#[gpui::test]
fn released_button_starts_no_drag_with_files_at_hand(cx: &mut TestAppContext) {
    let (_dir, grid, cx) = grid(&["a"], cx);
    for pressed in [true, false] {
        let is_pressed: fn() -> bool = if pressed { || true } else { || false };
        cx.update(|_, cx| AppState::set_mouse_pressed(is_pressed, cx));
        start_drag("cell-a", cx);
        let payload = grid.update_in(cx, |grid, window, cx| {
            handout::drag_payload(grid, window, cx)
        });
        assert_eq!(payload.is_some(), pressed);
        assert_eq!(cx.update(|_, cx| cx.has_active_drag()), pressed);
        // Die Dateien waren bereit, und losgelassen hat der Nutzer selbst.
        assert_eq!(errors(cx), [""; 0]);
        end_drag(cx);
    }
}

/// Das Fenster ging zu, bevor die Dateien fertig waren.
#[gpui::test]
fn failure_after_closing_the_window_is_still_reported(cx: &mut TestAppContext) {
    let (_dir, grid, cx) = grid(&["a"], cx);
    let id = only_entry(&grid, cx).id;
    let waiting = announce(&grid, &id, cx);
    start_drag("cell-a", cx);
    drop(grid);
    cx.update(|window, _| window.remove_window());
    cx.cx.run_until_parked();
    drop(waiting);
    cx.cx.run_until_parked();
    let errors = cx
        .cx
        .read(|cx| AppState::model(cx).read(cx).errors().to_vec());
    let unsaved = strings::drag_failed("a", &OutputError::Unsaved(None));
    assert_eq!(errors, [unsaved]);
}

/// Breite des Vorschaubilds; `Err` bei „Keine Vorschau“, `None` ohne beides.
fn thumb(grid: &Entity<Grid>, id: &str, cx: &mut VisualTestContext) -> Option<Result<i32, String>> {
    grid.read_with(cx, |grid, cx| match grid.thumbs.read(cx).slot(id)? {
        Slot::Ready { image, .. } => Some(Ok(image.size(0).width.0)),
        Slot::Failed { cause, .. } => Some(Err(cause.to_string())),
        Slot::Loading => None,
    })
}

fn edit(grid: &Entity<Grid>, id: &str, w: u32, cx: &mut VisualTestContext) {
    let (x, y, h) = (0, 0, 2);
    let edits = Edits {
        crop: Some(PixelRect { x, y, w, h }),
        objects: vec![],
    };
    let model = grid.read_with(cx, |grid, _| grid.model.clone());
    model.update(cx, |model, cx| model.save_edits(id, edits, cx));
}

fn only_entry(grid: &Entity<Grid>, cx: &mut VisualTestContext) -> Entry {
    grid.read_with(cx, |grid, cx| grid.model.read(cx).entries()[0].clone())
}

fn applied(grid: &Entity<Grid>, id: &str, cx: &mut VisualTestContext) -> u64 {
    grid.read_with(cx, |grid, cx| grid.model.read(cx).edits_applied(id))
}

/// Ein Stand, auf den ab jetzt jede Ausgabe wartet.
fn announce(grid: &Entity<Grid>, id: &str, cx: &mut VisualTestContext) -> Ticket {
    grid.read_with(cx, |grid, cx| {
        grid.model.read(cx).store().unwrap().announce(id)
    })
}

#[gpui::test]
fn old_thumbnail_stays_until_the_new_one_is_there(cx: &mut TestAppContext) {
    let (_dir, grid, cx) = grid(&["a"], cx);
    let id = only_entry(&grid, cx).id;
    assert_eq!(thumb(&grid, &id, cx), Some(Ok(8)));

    edit(&grid, &id, 5, cx);
    // Der Stempel ist gleich neu, aber jede Ausgabe wartet noch auf dieses Ticket.
    let slow = announce(&grid, &id, cx);
    cx.run_until_parked();
    assert!(only_entry(&grid, cx).edits.is_some());
    let running =
        |cx: &mut VisualTestContext| grid.read_with(cx, |grid, cx| grid.thumbs.read(cx).running());
    assert_eq!(running(cx), 1);
    assert_eq!(thumb(&grid, &id, cx), Some(Ok(8)));
    // Noch ein Stempel, aber kein zweiter Auftrag.
    edit(&grid, &id, 3, cx);
    let slower = announce(&grid, &id, cx);
    cx.run_until_parked();
    assert_eq!(running(cx), 1);
    assert_eq!(thumb(&grid, &id, cx), Some(Ok(8)));

    drop((slow, slower));
    cx.run_until_parked();
    // Der letzte Stand ist gescheitert, das gespeicherte Bild ist trotzdem zu sehen.
    assert_eq!(thumb(&grid, &id, cx), Some(Ok(3)));
    assert_eq!(running(cx), 0);
    edit(&grid, &id, 4, cx);
    cx.run_until_parked();
    assert_eq!(thumb(&grid, &id, cx), Some(Ok(4)));
    assert_eq!(errors(cx), [""; 0]);
}

#[gpui::test]
fn failed_thumbnail_is_tried_again_with_a_new_stamp(cx: &mut TestAppContext) {
    let (_dir, grid, cx) = grid(&["a"], cx);
    let entry = only_entry(&grid, cx);
    let original = std::fs::read(entry.original_path()).unwrap();
    edit(&grid, &entry.id, 5, cx);
    let slow = announce(&grid, &entry.id, cx);
    cx.run_until_parked();
    std::fs::remove_file(entry.original_path()).unwrap();
    std::fs::remove_file(only_entry(&grid, cx).shown_path()).unwrap();
    drop(slow);
    cx.run_until_parked();
    let failed = thumb(&grid, &entry.id, cx);
    assert!(matches!(failed, Some(Err(_))), "{failed:?}");

    std::fs::write(entry.original_path(), original).unwrap();
    edit(&grid, &entry.id, 3, cx);
    cx.run_until_parked();
    assert_eq!(thumb(&grid, &entry.id, cx), Some(Ok(3)));
}

/// Die Ausgabe hat den Zuschnitt begrenzt, aber da kam schon der nächste Stand.
#[gpui::test]
fn late_output_leaves_a_newer_state_alone(cx: &mut TestAppContext) {
    let (_dir, grid, cx) = grid(&["a"], cx);
    let id = only_entry(&grid, cx).id;
    edit(&grid, &id, 6, cx);
    cx.run_until_parked();
    let asked = only_entry(&grid, cx);
    let applied = applied(&grid, &asked.id, cx);
    RgbaImage::new(4, 6).save(asked.original_path()).unwrap();
    let model = grid.read_with(cx, |grid, _| grid.model.clone());
    let store = model.read_with(cx, |model, _| model.store().unwrap().clone());
    let output = futures::executor::block_on(store.output(&asked)).unwrap();
    assert_ne!(output.stamp, asked.stamp);

    edit(&grid, &id, 3, cx);
    model.update(cx, |model, cx| {
        model.output_ready(&asked, applied, &output, cx)
    });
    assert_eq!(only_entry(&grid, cx), asked);
    cx.run_until_parked();
    let saved = only_entry(&grid, cx);
    model.update(cx, |model, cx| {
        model.output_ready(&asked, applied, &output, cx)
    });
    assert_eq!(only_entry(&grid, cx), saved);
    assert_eq!(store.load().unwrap().entries, [saved]);
}

/// Zwei Ausgaben sind unterwegs, die ältere meldet sich zuletzt.
#[gpui::test]
fn older_output_does_not_replace_a_newer_one(cx: &mut TestAppContext) {
    let (_dir, grid, cx) = grid(&["a"], cx);
    let id = only_entry(&grid, cx).id;
    edit(&grid, &id, 6, cx);
    cx.run_until_parked();
    let asked = only_entry(&grid, cx);
    let applied = applied(&grid, &id, cx);
    let model = grid.read_with(cx, |grid, _| grid.model.clone());
    let store = model.read_with(cx, |model, _| model.store().unwrap().clone());
    let [older, newer] = [40, 90].map(|height| {
        RgbaImage::new(4, height)
            .save(asked.original_path())
            .unwrap();
        futures::executor::block_on(store.output(&asked)).unwrap()
    });
    assert_ne!(older.stamp, newer.stamp);

    for output in [&newer, &older] {
        model.update(cx, |model, cx| {
            model.output_ready(&asked, applied, output, cx)
        });
        assert_eq!(only_entry(&grid, cx).stamp, newer.stamp);
    }
}

/// Das Entfernen der Bearbeitung bringt den Stempel des Originals zurück.
#[gpui::test]
fn late_output_does_not_bring_removed_edits_back(cx: &mut TestAppContext) {
    let (_dir, grid, cx) = grid(&["a"], cx);
    let model = grid.read_with(cx, |grid, _| grid.model.clone());
    let store = model.read_with(cx, |model, _| model.store().unwrap().clone());
    let asked = only_entry(&grid, cx);
    let applied = applied(&grid, &asked.id, cx);
    edit(&grid, &asked.id, 5, cx);
    cx.run_until_parked();
    let output = futures::executor::block_on(store.output(&asked)).unwrap();

    model.update(cx, |model, cx| {
        model.save_edits(&asked.id, Edits::default(), cx)
    });
    cx.run_until_parked();
    assert_eq!(only_entry(&grid, cx), asked);
    model.update(cx, |model, cx| {
        model.output_ready(&asked, applied, &output, cx)
    });
    assert_eq!(only_entry(&grid, cx), asked);
}

/// Der Rollbalken beginnt unter der oberen Zeile, erreicht aber beide Enden.
#[gpui::test]
fn the_shorter_scrollbar_reaches_both_ends(cx: &mut TestAppContext) {
    let names: Vec<String> = (0..80).map(|n| n.to_string()).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let (_dir, grid, cx) = grid(&names, cx);
    grid.update(cx, |grid, cx| grid.set_top_inset(52., cx));
    cx.run_until_parked();
    let bar = cx.debug_bounds("scrollbar-overlay").expect("Rollbalken");
    let window = cx.update(|window, _| window.viewport_size());
    assert_eq!((bar.top(), bar.bottom()), (px(52.), window.height));

    // Erst Scrollen macht ihn sichtbar.
    cx.simulate_event(ScrollEvent {
        position: bar.center(),
        delta: ScrollDelta::Pixels(point(px(0.), px(-10.))),
        ..Default::default()
    });
    let max = grid.read_with(cx, |grid, _| {
        grid.scroll.0.borrow().base_handle.max_offset().y
    });
    assert!(max > px(0.));
    let x = bar.right() - px(4.);
    for (y, scrolled) in [
        (bar.bottom() - px(1.), max),
        (bar.center().y, max / 2.),
        (bar.top() + px(1.), px(0.)),
    ] {
        cx.simulate_click(point(x, y), Modifiers::none());
        let offset = grid.read_with(cx, |grid, _| grid.scroll.offset().y);
        assert!(
            (offset + scrolled).abs() < px(0.1),
            "{offset:?} statt -{scrolled:?}"
        );
    }
}
