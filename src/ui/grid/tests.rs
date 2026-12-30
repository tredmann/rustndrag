//! Übergabe an das System beim Herausziehen. Was `TestWindow` davon festhält,
//! ist außerhalb von GPUI nicht lesbar, deshalb wird hier `drag_payload` geprüft.

use std::sync::Arc;

use chrono::{Local, TimeZone as _};
use gpui::{Modifiers, TestAppContext, VisualTestContext, point};
use image::RgbaImage;
use tempfile::TempDir;

use super::*;
use crate::capture::{CaptureBackend, CaptureError, DisplayInfo, WindowInfo};
use crate::hotkeys::{Hotkeys, NoRegistrar};
use crate::library::{CaptureMode, Meta, NewEntry, Store};
use crate::settings::Settings;
use crate::ui::Paths;

struct NoCapture;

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

/// Ein Raster mit den Einträgen `names`; der letzte ist der neueste und steht vorn.
fn grid<'a>(
    names: &[&str],
    cx: &'a mut TestAppContext,
) -> (TempDir, Entity<Grid>, &'a mut VisualTestContext) {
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
        gpui_component::init(cx);
        AppState::init(
            paths,
            Ok(store),
            Settings::default(),
            Arc::new(NoCapture),
            Hotkeys::new(Box::new(NoRegistrar)),
            cx,
        );
        AppState::load_library(cx);
    });
    cx.run_until_parked();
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
        .update_in(cx, |grid, window, cx| grid.drag_payload(window, cx))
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
    assert!(grid.read_with(cx, |grid, _| grid.drag_files.is_some()));
    leave_window(cx);
    assert!(grid.read_with(cx, |grid, _| grid.drag_files.is_none()));
    assert_eq!(errors(cx), [""; 0]);
}

#[gpui::test]
fn files_that_are_too_late_end_the_drag_and_are_reported_once(cx: &mut TestAppContext) {
    let (_dir, grid, cx) = grid(&["a"], cx);
    start_drag("cell-a", cx);
    // Der Sender lebt weiter, liefert aber nichts.
    let (_sender, receiver) = mpsc::channel();
    let drag = grid.update(cx, |grid, _| {
        grid.drag_files = Some(receiver);
        grid.drag
    });
    leave_window(cx);
    assert!(!cx.update(|_, cx| cx.has_active_drag()));
    assert_eq!(errors(cx), [strings::DRAG_TIMEOUT]);

    let late = io::ErrorKind::NotFound.into();
    grid.update_in(cx, |grid, window, cx| {
        grid.drag_failed(drag, "a", &late, window, cx)
    });
    assert_eq!(errors(cx), [strings::DRAG_TIMEOUT]);
}

#[gpui::test]
fn late_failure_of_an_old_drag_leaves_the_new_one_alone(cx: &mut TestAppContext) {
    let (_dir, grid, cx) = grid(&["a", "b"], cx);
    start_drag("cell-a", cx);
    let old = grid.read_with(cx, |grid, _| grid.drag);
    end_drag(cx);
    start_drag("cell-b", cx);

    let late = io::ErrorKind::NotFound.into();
    grid.update_in(cx, |grid, window, cx| {
        grid.drag_failed(old, "a", &late, window, cx)
    });
    assert!(cx.update(|_, cx| cx.has_active_drag()));
    assert_eq!(errors(cx), [strings::drag_failed("a", &late)]);

    let current = grid.read_with(cx, |grid, _| grid.drag);
    grid.update_in(cx, |grid, window, cx| {
        grid.drag_failed(current, "b", &late, window, cx)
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
            grid.drag_files = Some(receiver);
            grid.drag
        }));
        leave_window(cx);
        end_drag(cx);
    }
    let late = io::ErrorKind::NotFound.into();
    for drag in drags {
        grid.update_in(cx, |grid, window, cx| {
            grid.drag_failed(drag, "a", &late, window, cx)
        });
    }
    assert_eq!(errors(cx), [strings::DRAG_TIMEOUT; 2]);
}
