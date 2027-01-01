//! Editor-Fenster auf der GPUI-Testplattform, mit Retina-Faktor 2 und Dateien nur
//! in Temp-Ordnern.

use std::cell::Cell;
use std::fs;
use std::rc::Rc;
use std::slice;
use std::sync::{Arc, Weak};

use chrono::{Local, TimeZone as _};
use gpui::{
    AnyWindowHandle, Bounds, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point,
    RenderImage, ScrollDelta, TestAppContext, VisualTestContext, point, px, size,
};
use gpui_component::Root;
use image::{Rgba, RgbaImage};
use tempfile::TempDir;

use super::canvas::Area;
use super::*;
use crate::edit::{self, Color, Object, Rect, Shape};
use crate::hotkeys::{Hotkeys, NoRegistrar};
use crate::library::{CaptureMode, EDITS_FILE, Entry, Meta, NewEntry, Store, StoreError};
use crate::platform::draw;
use crate::settings::Settings;
use crate::ui::Paths;
use crate::ui::grid::tests::NoCapture;

struct Library {
    _dir: TempDir,
    store: Store,
    exits: Rc<Cell<usize>>,
}

/// Der Zustand ohne Fenster, mit Aufnahmen dieser Namen und Größen.
fn start(captures: &[(&str, u32, u32)], cx: &mut TestAppContext) -> Library {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::resolve(Some(dir.path().into())).unwrap();
    let store = Store::open(paths.library.clone()).unwrap();
    for (index, (name, width, height)) in captures.iter().enumerate() {
        store
            .add(NewEntry {
                image: RgbaImage::from_pixel(*width, *height, Rgba([10, 20, 30, 255])),
                meta: Meta {
                    version: 1,
                    name: name.to_string(),
                    captured_at: Local.timestamp_opt(index as i64, 0).unwrap(),
                    mode: CaptureMode::Region,
                    app_name: None,
                    window_title: None,
                    width: *width,
                    height: *height,
                    scale: 2.,
                    extra: Default::default(),
                },
            })
            .unwrap();
    }
    let exits = Rc::new(Cell::new(0));
    cx.update(|cx| {
        gpui_component::init(cx);
        let hotkeys = Hotkeys::new(Box::new(NoRegistrar));
        let (settings, backend) = (Settings::default(), Arc::new(NoCapture));
        AppState::init(paths, Ok(store.clone()), settings, backend, hotkeys, cx);
        let seen = exits.clone();
        AppState::set_exit(move |_| seen.set(seen.get() + 1), cx);
        AppState::model(cx).update(cx, |model, _| {
            // Endgültig im Temp-Ordner, nie in den echten Papierkorb.
            model.set_delete(|entry| {
                fs::remove_dir_all(&entry.dir).map_err(|source| StoreError::Io {
                    path: entry.dir.clone(),
                    source,
                })
            });
        });
        AppState::load_library(cx);
    });
    cx.run_until_parked();
    Library {
        _dir: dir,
        store,
        exits,
    }
}

fn entry(name: &str, cx: &mut TestAppContext) -> Entry {
    cx.read(|cx| {
        let model = AppState::model(cx);
        let mut entries = model.read(cx).entries().iter();
        entries.find(|e| e.meta.name == name).unwrap().clone()
    })
}

fn open(name: &str, cx: &mut TestAppContext) -> (Entity<EditorWindow>, VisualTestContext) {
    let id = entry(name, cx).id;
    cx.update(|cx| AppState::show_editor(&id, cx));
    cx.run_until_parked();
    let editors = editors(cx);
    let (handle, editor) = editors
        .into_iter()
        .find(|(_, editor)| editor.read_with(cx, |editor, _| editor.id == id))
        .expect("kein Editor offen");
    (editor, VisualTestContext::from_window(handle, cx))
}

fn editors(cx: &mut TestAppContext) -> Vec<(AnyWindowHandle, Entity<EditorWindow>)> {
    cx.update(|cx| {
        let windows = cx.windows().into_iter();
        let editor = |handle: AnyWindowHandle| {
            let root = handle.downcast::<Root>()?.read(cx).ok()?;
            let editor = root.view().clone().downcast::<EditorWindow>().ok()?;
            Some((handle, editor))
        };
        windows.filter_map(editor).collect()
    })
}

fn save(name: &str, edits: Edits, cx: &mut TestAppContext) {
    let id = entry(name, cx).id;
    cx.update(|cx| {
        AppState::model(cx).update(cx, |model, cx| model.save_edits(&id, edits, cx));
    });
}

/// Lässt das nächste Speichern scheitern und danach wieder zu.
fn fail_to_save(name: &str, cx: &mut TestAppContext) {
    let path = entry(name, cx).dir.join(EDITS_FILE);
    let saved = fs::read(&path).ok();
    fs::write(&path, "{").unwrap();
    save(name, crop(0, 0, 11, 11), cx);
    cx.run_until_parked();
    match saved {
        Some(saved) => fs::write(&path, saved).unwrap(),
        None => fs::remove_file(&path).unwrap(),
    }
}

fn delete(name: &str, cx: &mut TestAppContext) {
    let id = entry(name, cx).id;
    cx.update(|cx| {
        AppState::model(cx).update(cx, |model, cx| {
            model.select(&id, false, cx);
            model.delete_selected(cx).unwrap();
        })
    });
}

fn quit(cx: &mut TestAppContext) {
    cx.update(AppState::quit);
    cx.run_until_parked();
}

fn pixel_rect(x: u32, y: u32, w: u32, h: u32) -> PixelRect {
    PixelRect { x, y, w, h }
}

fn crop(x: u32, y: u32, w: u32, h: u32) -> Edits {
    Edits {
        crop: Some(pixel_rect(x, y, w, h)),
        objects: vec![],
    }
}

fn frame(x: f64, y: f64, w: f64, h: f64) -> Object {
    Object {
        shape: Shape::Rect {
            rect: Rect { x, y, w, h },
            line: 3.,
        },
        color: Color::Red,
    }
}

fn objects(objects: Vec<Object>) -> Edits {
    Edits {
        crop: None,
        objects,
    }
}

// ---- Umrechnung

/// Eine Fläche von 1100 × 700 Punkten, 60 unter der Oberkante des Fensters.
fn view(shown: PixelRect, device: f32) -> View {
    let mut view = View::new();
    view.place(
        Bounds::new(point(px(0.), px(60.)), size(px(1100.), px(700.))),
        device,
    );
    view.show(shown);
    view
}

fn assert_near(found: edit::Point, expected: (f64, f64)) {
    let off = (found.x - expected.0).hypot(found.y - expected.1);
    assert!(off < 0.01, "{found:?} statt {expected:?}");
}

fn at(x: f64, y: f64) -> edit::Point {
    edit::Point { x, y }
}

#[test]
fn small_image_is_centred_with_one_pixel_per_device_pixel() {
    let view = view(pixel_rect(0, 0, 400, 300), 2.);
    assert_eq!(view.zoom(), 1.);
    assert_eq!(view.to_window(at(0., 0.)), point(px(450.), px(335.)));
    assert_eq!(view.to_window(at(400., 300.)), point(px(650.), px(485.)));
    assert_near(view.to_image(point(px(451.), px(336.))), (2., 2.));
}

#[test]
fn large_image_is_fitted_and_follows_the_size_of_the_window() {
    // 2200 Gerätepixel ohne den Rand von je 16 Punkten.
    let mut view = view(pixel_rect(0, 0, 4272, 1000), 2.);
    assert_eq!(view.zoom(), 0.5);
    assert_eq!(view.to_window(at(0., 500.)), point(px(16.), px(410.)));
    assert_eq!(view.to_window(at(4272., 500.)), point(px(1084.), px(410.)));
    let half = Bounds::new(point(px(0.), px(0.)), size(px(550.), px(700.)));
    view.place(half, 2.);
    let fitted = 1036. / 4272.;
    assert_eq!(view.zoom(), fitted);

    view.zoom_in();
    assert_eq!(view.zoom(), 0.25);
    view.zoom_in();
    assert_eq!(view.zoom(), 0.5);
    view.place(
        Bounds::new(point(px(0.), px(0.)), size(px(1100.), px(700.))),
        2.,
    );
    view.zoom_in();
    view.place(half, 2.);
    assert_eq!(view.zoom(), 0.75, "gewählter Zoom bleibt");
    view.fit();
    assert_eq!(view.zoom(), fitted);
}

#[test]
fn zoom_has_fixed_steps_and_stops_at_both_ends() {
    let mut view = view(pixel_rect(0, 0, 7000, 1000), 2.);
    let fitted = view.zoom();
    assert!((0.25..0.5).contains(&fitted));
    let steps = |view: &mut View, step: fn(&mut View)| {
        let mut found = Vec::new();
        for _ in 0..10 {
            step(view);
            found.push(view.zoom());
        }
        found.dedup();
        found
    };
    let up = steps(&mut view, View::zoom_in);
    assert_eq!(up, [0.5, 0.75, 1., 1.5, 2., 4., 8.]);
    let down = steps(&mut view, View::zoom_out);
    assert_eq!(down, [4., 2., 1.5, 1., 0.75, 0.5, 0.25, 0.1]);
}

/// Riesige Bilder passen nur unter 10 % hinein.
#[test]
fn zooming_out_of_a_tiny_fit_changes_nothing() {
    let mut view = view(pixel_rect(0, 0, 40_000, 1000), 2.);
    let fitted = view.zoom();
    assert!(fitted < 0.1);
    view.zoom_out();
    assert_eq!(view.zoom(), fitted);
    view.place(
        Bounds::new(point(px(0.), px(0.)), size(px(550.), px(700.))),
        2.,
    );
    assert_eq!(view.zoom(), 1036. / 40_000., "bleibt eingepasst");
    view.zoom_in();
    assert_eq!(view.zoom(), 0.1);
}

#[test]
fn zooming_keeps_the_middle_of_the_window() {
    let mut view = view(pixel_rect(0, 0, 4000, 4000), 2.);
    let middle = point(px(550.), px(410.));
    for _ in 0..3 {
        view.zoom_in();
    }
    view.scroll(point(px(-120.), px(64.)));
    assert_eq!(view.zoom(), 1.);
    let before = view.to_image(middle);
    for step in [View::zoom_in, View::zoom_in, View::zoom_out] {
        step(&mut view);
        let after = view.to_image(middle);
        // Das Bild liegt auf ganzen Gerätepixeln.
        assert!(
            (after.x - before.x).abs() <= 1.,
            "{after:?} statt {before:?}"
        );
        assert!(
            (after.y - before.y).abs() <= 1.,
            "{after:?} statt {before:?}"
        );
    }
}

#[test]
fn scrolling_moves_the_image_and_ends_at_its_edges() {
    let mut view = view(pixel_rect(0, 0, 4272, 1000), 2.);
    view.zoom_in();
    view.zoom_in();
    assert_eq!(view.zoom(), 1.);
    let before = view.to_window(at(0., 0.));
    view.scroll(point(px(-30.), px(-30.)));
    let after = view.to_window(at(0., 0.));
    assert_eq!(after.x - before.x, px(-30.));
    assert_eq!(after.y, before.y, "die Höhe passt ganz hinein");

    // Der Rand bleibt auch am Ende, damit die Griffe dort erreichbar sind.
    view.scroll(point(px(9999.), px(0.)));
    assert_eq!(view.to_window(at(0., 0.)).x, px(16.));
    view.scroll(point(px(-9999.), px(0.)));
    assert_eq!(view.to_window(at(4272., 0.)).x, px(1084.));
    view.scroll(point(px(10.), px(0.)));
    assert_eq!(
        view.to_window(at(4272., 0.)).x,
        px(1094.),
        "ohne Anlauf zurück"
    );
}

/// Passt das Bild gerade noch hinein, aber ohne den Rand, lässt es sich schieben.
#[test]
fn image_as_wide_as_the_window_can_be_scrolled_by_the_margin() {
    let mut view = view(pixel_rect(0, 0, 2200, 1000), 2.);
    view.zoom_in();
    assert_eq!(view.zoom(), 1.);
    view.scroll(point(px(9999.), px(0.)));
    assert_eq!(view.to_window(at(0., 0.)).x, px(16.));
    view.scroll(point(px(-9999.), px(0.)));
    assert_eq!(view.to_window(at(2200., 0.)).x, px(1084.));
}

#[test]
fn tiny_surface_keeps_a_usable_zoom() {
    let mut view = view(pixel_rect(0, 0, 400, 300), 2.);
    view.place(
        Bounds::new(point(px(0.), px(0.)), size(px(20.), px(20.))),
        2.,
    );
    assert!(view.zoom() > 0.);
    assert!(view.to_image(point(px(1.), px(1.))).x.is_finite());
}

#[test]
fn crop_is_shown_alone_in_coordinates_of_the_original() {
    let mut view = view(pixel_rect(1000, 500, 2136, 700), 2.);
    assert_eq!(view.zoom(), 1.);
    assert_eq!(view.to_window(at(1000., 500.)), point(px(16.), px(235.)));
    let visible = Area {
        x0: 1000,
        y0: 500,
        x1: 3136,
        y1: 1200,
    };
    assert_eq!(view.visible(0), visible);
    assert_eq!(view.visible(512), visible, "nie über den Zuschnitt hinaus");
    view.show(pixel_rect(0, 0, 4272, 1400));
    assert_eq!(view.to_window(at(0., 0.)), point(px(16.), px(235.)));
}

#[test]
fn window_and_image_coordinates_are_inverse() {
    for device in [1., 2.] {
        let mut view = view(pixel_rect(30, 40, 5120, 2880), device);
        for _ in 0..8 {
            view.zoom_in();
            view.scroll(point(px(-317.3), px(-95.6)));
            for (x, y) in [(0., 0.), (30., 40.), (2000.5, 1111.25), (5150., 2920.)] {
                assert_near(view.to_image(view.to_window(at(x, y))), (x, y));
            }
        }
    }
}

// ---- Objekte und Original

fn layer_images(layers: &Layers) -> Vec<*const RenderImage> {
    layers.sprites().map(|(_, i)| Arc::as_ptr(&i)).collect()
}

/// Jedes Objekt liegt auf genau den Gerätepixeln, die `draw` auch im fertigen Bild
/// färbt.
#[test]
fn layers_hit_the_same_pixels_as_the_finished_image() {
    let shapes = vec![
        frame(40.3, 30.7, 120., 80.),
        Object {
            shape: Shape::Arrow {
                from: at(20., 150.),
                to: at(180.5, 90.),
                line: 2.,
            },
            color: Color::Blue,
        },
        Object {
            shape: Shape::Text {
                at: at(60., 50.),
                text: "Ärger".into(),
                size: 16.,
            },
            color: Color::Black,
        },
    ];
    let edits = objects(shapes);
    let white = RgbaImage::from_pixel(200, 160, Rgba([255; 4]));
    let finished = draw::compose(&white, &edits, 2.).unwrap();
    let mut layers = Layers::default();
    let view = view(pixel_rect(0, 0, 200, 160), 2.);
    layers.update(&edits.objects, 2., &view, None);
    let mut shown = white;
    for (area, image) in layers.sprites() {
        let (bytes, width) = (image.as_bytes(0).unwrap(), image.size(0).width.0 as usize);
        assert_eq!(i64::from(image.size(0).width.0), area.x1 - area.x0);
        for (index, bgra) in bytes.as_chunks::<4>().0.iter().enumerate() {
            let (x, y) = (
                area.x0 as usize + index % width,
                area.y0 as usize + index / width,
            );
            let alpha = f64::from(bgra[3]) / 255.;
            let pixel = shown.get_pixel_mut(x as u32, y as u32);
            for (channel, source) in [2, 1, 0].into_iter().enumerate() {
                let under = f64::from(pixel[channel]);
                let over = f64::from(bgra[source]);
                pixel[channel] = (over * alpha + under * (1. - alpha)).round() as u8;
            }
        }
    }
    for (x, y, pixel) in shown.enumerate_pixels() {
        let expected = finished.get_pixel(x, y);
        for channel in 0..3 {
            let off = pixel[channel].abs_diff(expected[channel]);
            assert!(off <= 4, "{x}/{y}: {pixel:?} statt {expected:?}");
        }
    }
}

#[test]
fn only_changed_objects_are_drawn_again() {
    let mut view = view(pixel_rect(0, 0, 400, 300), 2.);
    let mut layers = Layers::default();
    let (a, b, c) = (
        frame(10., 10., 50., 50.),
        frame(100., 10., 50., 50.),
        frame(200., 10., 50., 50.),
    );
    let mut show = |objects: &[Object], view: &View| {
        let replaced = layers.update(objects, 2., view, None).len();
        (layer_images(&layers), replaced)
    };
    let (first, _) = show(&[a.clone(), b.clone(), c.clone()], &view);
    let larger = frame(100., 10., 51., 50.);
    let (second, replaced) = show(&[a.clone(), larger.clone(), c.clone()], &view);
    assert_eq!((first[0], first[2]), (second[0], second[2]));
    assert_ne!(first[1], second[1]);
    assert_eq!(replaced, 1);
    let (third, replaced) = show(&[larger.clone(), c.clone()], &view);
    assert_eq!(third, second[1..]);
    assert_eq!(replaced, 1);
    view.zoom_in();
    let (fourth, replaced) = show(&[larger, c], &view);
    assert!(fourth.iter().all(|image| !third.contains(image)));
    assert_eq!(replaced, 2);
}

#[test]
fn moved_object_keeps_its_image() {
    let mut view = view(pixel_rect(0, 0, 400, 300), 2.);
    let mut layers = Layers::default();
    let (a, b) = (frame(10., 10., 50., 50.), frame(100., 10., 50., 50.));
    layers.update(&[a.clone(), b.clone()], 2., &view, None);
    let images = layer_images(&layers);
    let area = |layers: &Layers, index| layers.sprites().nth(index).unwrap().0;
    assert_eq!(area(&layers, 1).x0, 97);

    // b liegt jetzt, wo a war; jedes behält trotzdem sein Bild.
    let moved = [frame(300., 200., 50., 50.), a.clone()];
    assert_eq!(layers.update(&moved, 2., &view, None).len(), 0);
    assert_eq!((area(&layers, 0).x0, area(&layers, 0).y0), (297, 197));
    assert_eq!((area(&layers, 1).x0, area(&layers, 1).y0), (7, 7));
    let mut kept = layer_images(&layers);
    kept.sort();
    let mut expected = images.clone();
    expected.sort();
    assert_eq!(kept, expected);

    // Bei 75 % trifft ein Bildpixel kein ganzes Gerätepixel mehr.
    view.zoom_out();
    assert_eq!(view.zoom(), 0.75);
    layers.update(&[a.clone(), b.clone()], 2., &view, None);
    let images = layer_images(&layers);
    let dragged = [a.clone(), frame(101., 10., 50., 50.)];
    assert_eq!(layers.update(&dragged, 2., &view, Some(1)).len(), 0);
    assert_eq!(layer_images(&layers), images, "beim Ziehen");
    let replaced = layers.update(&dragged, 2., &view, None);
    assert_eq!(replaced.len(), 1, "danach liegt es genau");
    assert_eq!(layer_images(&layers)[0], images[0]);
}

/// Das Bild eines großen Objekts ist beschnitten. Hereingezogenes muss dazukommen.
#[test]
fn moving_a_partly_drawn_object_draws_what_comes_into_sight() {
    let mut view = view(pixel_rect(0, 0, 8000, 2000), 2.);
    while view.zoom() < 2. {
        view.zoom_in();
    }
    let mut layers = Layers::default();
    let full = |x: f64| Area {
        x0: ((x - 3.) * 2.) as i64,
        y0: 2 * 97,
        x1: ((x + 7003.) * 2.) as i64,
        y1: 2 * 1803,
    };
    view.scroll(point(px(99999.), px(0.)));
    for step in 0..100 {
        let x = 500. - 50. * f64::from(step);
        layers.update(&[frame(x, 100., 7000., 1700.)], 2., &view, Some(0));
        let needed = full(x).intersect(&view.visible(0));
        let (area, _) = layers.sprites().next().unwrap();
        assert!(
            needed.is_empty() || area.contains(&needed),
            "{area:?} statt {needed:?}"
        );
        assert!(full(x).contains(&area));
    }
}

/// Bei 800 % wäre dieser Rahmen über 32.000 Gerätepixel breit.
#[test]
fn large_objects_are_drawn_in_parts_and_rarely_while_scrolling() {
    let mut view = view(pixel_rect(0, 0, 4096, 2000), 2.);
    for _ in 0..9 {
        view.zoom_in();
    }
    assert_eq!(view.zoom(), 8.);
    let object = [frame(0., 0., 4096., 2000.)];
    let mut layers = Layers::default();
    let full = Area {
        x0: -24,
        y0: -24,
        x1: 4096 * 8 + 24,
        y1: 2000 * 8 + 24,
    };
    let (mut drawn, mut steps) = (0, 0);
    view.scroll(point(px(99999.), px(99999.)));
    for _ in 0..600 {
        drawn += layers.update(&object, 2., &view, None).len();
        let (area, image) = layers.sprites().next().expect("nicht gezeichnet");
        assert!(area.contains(&full.intersect(&view.visible(0))));
        assert!(image.size(0).width.0 <= 2200 + 2 * 512);
        view.scroll(point(px(-20.), px(0.)));
        steps += 1;
    }
    // 40 Gerätepixel je Schritt, 512 Rand.
    assert!(drawn <= steps / 12, "{drawn} von {steps}");
}

#[test]
fn objects_out_of_sight_cost_nothing_and_extreme_ones_are_harmless() {
    let view = view(pixel_rect(100, 100, 50, 50), 2.);
    let mut layers = Layers::default();
    let hidden = [
        frame(0., 0., 20., 20.),
        frame(1e300, 1e300, 1e300, 1e300),
        frame(-1e9, -1e9, 1., 1.),
    ];
    layers.update(&hidden, 2., &view, None);
    assert_eq!(layers.sprites().count(), 0);
    layers.update(&[frame(-1e9, 110., 2e9, 10.)], 2., &view, None);
    let (area, _) = layers.sprites().next().unwrap();
    assert_eq!((area.x0, area.x1), (100, 150));
}

#[test]
fn image_too_large_for_one_texture_is_split_without_gaps() {
    let image = RgbaImage::from_fn(16_400, 2, |x, _| Rgba([(x % 251) as u8, 0, 7, 255]));
    let original = Original::new(image);
    assert_eq!((original.width, original.height), (16_400, 2));
    let parts: Vec<_> = original.tiles.iter().map(|(part, _)| *part).collect();
    assert_eq!(
        parts,
        [pixel_rect(0, 0, 16_384, 2), pixel_rect(16_384, 0, 16, 2)]
    );
    let first = &original.tiles[1].1.as_bytes(0).unwrap()[..4];
    assert_eq!(first, [7, 0, (16_384 % 251) as u8, 255], "BGRA");
}

// ---- Fenster

fn double_click(cell: &'static str, window: &mut VisualTestContext) {
    let position = window.debug_bounds(cell).unwrap().center();
    let (modifiers, button) = (Modifiers::none(), MouseButton::Left);
    for click_count in [1, 2] {
        window.simulate_event(MouseDownEvent {
            position,
            modifiers,
            button,
            click_count,
            first_mouse: false,
        });
        window.simulate_event(MouseUpEvent {
            position,
            modifiers,
            button,
            click_count,
        });
    }
}

#[gpui::test]
fn double_click_opens_one_editor_per_capture(cx: &mut TestAppContext) {
    let _library = start(&[("a", 40, 30), ("b", 40, 30)], cx);
    cx.update(AppState::show_library);
    cx.run_until_parked();
    let mut grid = VisualTestContext::from_window(cx.windows()[0], cx);
    let a = grid.debug_bounds("cell-a").unwrap().center();
    grid.simulate_click(a, Modifiers::none());
    assert_eq!(editors(cx).len(), 0, "ein einfacher Klick wählt nur aus");

    double_click("cell-a", &mut grid);
    double_click("cell-b", &mut grid);
    let open = editors(cx);
    let title = |handle: AnyWindowHandle, cx: &TestAppContext| {
        VisualTestContext::from_window(handle, cx).window_title()
    };
    let titles: Vec<_> = open.iter().map(|(h, _)| title(*h, cx).unwrap()).collect();
    assert_eq!(titles, ["a", "b"]);

    double_click("cell-a", &mut grid);
    assert_eq!(editors(cx).len(), 2);
    let active = cx.update(|cx| cx.active_window().unwrap());
    assert_eq!(active, open[0].0, "nach vorn geholt");
}

#[gpui::test]
fn window_has_the_given_size_and_shows_the_image(cx: &mut TestAppContext) {
    let _library = start(&[("a", 40, 30)], cx);
    let (editor, mut window) = open("a", cx);
    let size_of = window.update(|window, _| window.viewport_size());
    assert_eq!(size_of, size(px(1100.), px(760.)));
    let middle = window.debug_bounds("canvas").unwrap().center();
    editor.read_with(cx, |editor, _| {
        assert!(editor.original().is_some());
        assert_eq!(editor.view.zoom(), 1.);
        let corner = editor.view.to_window(at(0., 0.));
        assert_eq!(corner, middle - point(px(10.), px(7.5)));
    });
}

#[gpui::test]
fn title_follows_a_renaming(cx: &mut TestAppContext) {
    let _library = start(&[("a", 40, 30)], cx);
    let (_editor, mut window) = open("a", cx);
    let id = entry("a", cx).id;
    cx.update(|cx| {
        AppState::model(cx).update(cx, |model, cx| model.rename(&id, "Karte", cx).unwrap())
    });
    cx.run_until_parked();
    assert_eq!(window.window_title().as_deref(), Some("Karte"));
}

#[gpui::test]
fn captures_that_are_unknown_broken_or_being_deleted_open_nothing(cx: &mut TestAppContext) {
    let library = start(&[("a", 40, 30)], cx);
    let broken = library
        .store
        .add(NewEntry {
            image: RgbaImage::new(40, 30),
            meta: entry("a", cx).meta,
        })
        .unwrap();
    fs::write(broken.dir.join(EDITS_FILE), "{").unwrap();
    cx.update(AppState::load_library);
    cx.run_until_parked();
    assert_eq!(cx.read(|cx| AppState::model(cx).read(cx).broken().len()), 1);
    cx.update(|cx| {
        AppState::show_editor("gibt es nicht", cx);
        AppState::show_editor(&broken.id, cx);
    });
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 0);

    let id = entry("a", cx).id;
    delete("a", cx);
    cx.update(|cx| AppState::show_editor(&id, cx));
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 0);
    assert_eq!(library.exits.get(), 0);
}

#[gpui::test]
fn deleting_closes_only_the_editor_of_that_capture(cx: &mut TestAppContext) {
    let library = start(&[("a", 40, 30), ("b", 40, 30)], cx);
    let (a, _) = open("a", cx);
    let (b, _) = open("b", cx);
    drop(a);
    delete("a", cx);
    cx.run_until_parked();
    let left: Vec<_> = editors(cx).into_iter().map(|(_, editor)| editor).collect();
    assert_eq!(left, [b]);
    assert_eq!(library.exits.get(), 0);
}

#[gpui::test]
fn asking_twice_while_the_window_opens_gives_one_window(cx: &mut TestAppContext) {
    let _library = start(&[("a", 40, 30)], cx);
    let id = entry("a", cx).id;
    for _ in 0..2 {
        cx.update(|cx| AppState::show_editor(&id, cx));
    }
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);
}

/// Das Fenster ist noch nicht da, wenn die Aufnahme verschwindet.
#[gpui::test(iterations = 30)]
fn deleting_while_the_window_opens_leaves_no_window(cx: &mut TestAppContext) {
    let library = start(&[("a", 40, 30)], cx);
    let id = entry("a", cx).id;
    cx.update(|cx| AppState::show_editor(&id, cx));
    delete("a", cx);
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 0);
    // Sonst bliebe die App ohne Fenster offen.
    assert_eq!(library.exits.get(), 1);
}

/// Der ungünstigste Moment: Die Aufnahme ist weg, bevor das Fenster gebaut wird.
#[gpui::test]
fn window_for_a_capture_that_is_already_gone_closes_itself(cx: &mut TestAppContext) {
    let library = start(&[("a", 40, 30)], cx);
    let id = entry("a", cx).id;
    cx.update(|cx| AppState::show_editor(&id, cx));
    cx.update(|cx| AppState::model(cx).update(cx, |model, _| *model = LibraryModel::new(None)));
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 0);
    assert_eq!(library.exits.get(), 1);
}

#[gpui::test]
fn no_editor_opens_while_the_app_is_quitting(cx: &mut TestAppContext) {
    let _library = start(&[("a", 40, 30)], cx);
    let id = entry("a", cx).id;
    let _stuck = cx.update(|cx| {
        let jobs = AppState::model(cx).read(cx).jobs().clone();
        jobs.start(crate::ui::Job::Delete)
    });
    quit(cx);
    cx.update(|cx| AppState::show_editor(&id, cx));
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 0);
}

#[gpui::test(iterations = 10)]
fn quitting_while_the_window_opens_ends_the_app_once(cx: &mut TestAppContext) {
    let library = start(&[("a", 40, 30)], cx);
    let id = entry("a", cx).id;
    cx.update(|cx| AppState::show_editor(&id, cx));
    quit(cx);
    assert_eq!(library.exits.get(), 1);
}

#[gpui::test]
fn open_editor_keeps_the_app_running(cx: &mut TestAppContext) {
    let library = start(&[("a", 40, 30), ("b", 40, 30)], cx);
    cx.update(AppState::show_library);
    cx.run_until_parked();
    let grid = cx.windows()[0];
    let (_, mut a) = open("a", cx);
    let (_, mut b) = open("b", cx);
    grid.update(cx, |_, window, _| window.remove_window())
        .unwrap();
    cx.run_until_parked();
    a.simulate_keystrokes("escape");
    assert_eq!(cx.windows().len(), 2, "Esc schließt nie");
    a.simulate_keystrokes("cmd-w");
    assert_eq!((cx.windows().len(), library.exits.get()), (1, 0));
    b.simulate_keystrokes("cmd-w");
    assert_eq!((cx.windows().len(), library.exits.get()), (0, 1));
}

#[gpui::test]
fn quitting_commits_every_editor_before_refusing_new_work(cx: &mut TestAppContext) {
    let library = start(&[("a", 40, 30), ("b", 40, 30)], cx);
    let editors = [open("a", cx).0, open("b", cx).0];
    // Ein offener Auftrag, damit das Beenden wirklich wartet.
    save("a", crop(0, 0, 12, 12), cx);
    quit(cx);
    for editor in &editors {
        assert_eq!(editor.read_with(cx, |e, _| e.commits.clone()), [false]);
    }
    assert_eq!(library.exits.get(), 1);
}

#[gpui::test]
fn unreadable_image_says_why_and_the_window_still_closes(cx: &mut TestAppContext) {
    let _library = start(&[("a", 40, 30), ("b", 40, 30)], cx);
    let path = entry("a", cx).original_path();
    fs::write(&path, "kein Bild").unwrap();
    fs::remove_file(entry("b", cx).original_path()).unwrap();
    let cause = |editor: &Entity<EditorWindow>, cx: &TestAppContext| {
        editor.read_with(cx, |editor, _| match &editor.picture {
            Picture::Failed(cause) => cause.to_string(),
            _ => panic!("geladen"),
        })
    };
    let (a, mut window) = open("a", cx);
    assert_eq!(cause(&a, cx), "Die Bilddatei lässt sich nicht lesen");
    let (b, _) = open("b", cx);
    assert_eq!(
        cause(&b, cx),
        "Die Bilddatei lässt sich nicht lesen: Datei oder Ordner nicht gefunden"
    );
    window.simulate_keystrokes("cmd-+ cmd-0 cmd-w");
    assert_eq!(cx.windows().len(), 1);
}

fn closing(editor: &Entity<EditorWindow>, cx: &TestAppContext) -> Closing {
    editor.read_with(cx, |editor, _| editor.closing)
}

#[gpui::test]
fn closing_waits_for_the_save_and_says_so(cx: &mut TestAppContext) {
    let library = start(&[("a", 40, 30)], cx);
    let (editor, mut window) = open("a", cx);
    save("a", crop(0, 0, 12, 12), cx);
    for _ in 0..2 {
        assert!(!window.simulate_close());
        assert_eq!(closing(&editor, cx), Closing::Waiting);
    }
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
    });
    assert!(window.debug_bounds("closing").is_some());
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 0);
    let saved = library.store.load().unwrap().entries.remove(0);
    assert_eq!(saved.edits, Some(crop(0, 0, 12, 12)));
    assert_eq!(library.exits.get(), 1);
}

#[gpui::test]
fn failed_save_keeps_the_window_open_once_and_then_discards(cx: &mut TestAppContext) {
    let library = start(&[("a", 40, 30)], cx);
    let (editor, mut window) = open("a", cx);
    save("a", crop(0, 0, 20, 20), cx);
    cx.run_until_parked();
    fail_to_save("a", cx);
    assert!(window.debug_bounds("edits-error").is_some());
    window.simulate_keystrokes("cmd-w");
    assert!(matches!(closing(&editor, cx), Closing::Warned(_)));
    // Eine neue Änderung zählt wieder von vorn.
    fail_to_save("a", cx);
    assert!(!window.simulate_close());

    window.simulate_keystrokes("cmd-w");
    assert_eq!(cx.windows().len(), 0);
    let a = entry("a", cx);
    assert_eq!(a.edits, Some(crop(0, 0, 20, 20)));
    let error = cx.read(|cx| AppState::model(cx).read(cx).edits_error(&a.id).cloned());
    assert_eq!(error, None);
    // Auch das Beenden nach dem letzten Fenster warnt nicht mehr.
    assert_eq!(library.exits.get(), 1);
}

/// Auch eine Änderung, die beim Beenden gar nicht erst angenommen wird.
#[gpui::test]
fn refused_change_makes_the_next_close_the_first_again(cx: &mut TestAppContext) {
    let _library = start(&[("a", 40, 30), ("b", 40, 30)], cx);
    let (editor, mut window) = open("a", cx);
    fail_to_save("a", cx);
    assert!(!window.simulate_close());
    assert!(matches!(closing(&editor, cx), Closing::Warned(_)));
    // Eine andere Aufnahme ändert daran nichts.
    save("b", crop(0, 0, 12, 12), cx);
    cx.run_until_parked();
    assert!(matches!(closing(&editor, cx), Closing::Warned(_)));

    let jobs = cx.read(|cx| AppState::model(cx).read(cx).jobs().clone());
    jobs.close();
    save("a", crop(0, 0, 13, 13), cx);
    cx.run_until_parked();
    assert_eq!(closing(&editor, cx), Closing::No);
    assert!(!window.simulate_close(), "zählt wieder als erstes");
    assert!(window.simulate_close());
}

#[gpui::test]
fn further_editors_open_beside_the_previous_one(cx: &mut TestAppContext) {
    let names = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"];
    let captures: Vec<_> = names.iter().map(|name| (*name, 40, 30)).collect();
    let _library = start(&captures, cx);
    let bounds = |window: &mut VisualTestContext| window.update(|window, _| window.bounds());
    let mut all: Vec<Bounds<Pixels>> = Vec::new();
    for name in names {
        let (_, mut window) = open(name, cx);
        let bounds = bounds(&mut window);
        assert!(!all.iter().any(|other| other.origin == bounds.origin));
        assert!(bounds.right() <= px(1920.) && bounds.bottom() <= px(1080.));
        all.push(bounds);
    }
    assert_eq!(all[1].origin - all[0].origin, point(px(24.), px(24.)));
    // Gleich nacheinander, das erste Fenster ist noch nicht da.
    for (_, mut window) in editors(cx)
        .into_iter()
        .map(|(handle, _)| (handle, VisualTestContext::from_window(handle, cx)))
    {
        window.update(|window, _| window.remove_window());
    }
    cx.run_until_parked();
    let ids = ["a", "b"].map(|name| entry(name, cx).id);
    cx.update(|cx| ids.iter().for_each(|id| AppState::show_editor(id, cx)));
    cx.run_until_parked();
    let mut origins = editors(cx).into_iter().map(|(handle, _)| {
        let mut window = VisualTestContext::from_window(handle, cx);
        bounds(&mut window).origin
    });
    assert_ne!(origins.next(), origins.next());
}

#[gpui::test]
fn save_that_fails_while_closing_keeps_the_window_open(cx: &mut TestAppContext) {
    let _library = start(&[("a", 40, 30)], cx);
    let (editor, mut window) = open("a", cx);
    let path = entry("a", cx).dir.join(EDITS_FILE);
    fs::write(&path, "{").unwrap();
    save("a", crop(0, 0, 12, 12), cx);
    assert!(!window.simulate_close());
    cx.run_until_parked();
    assert!(matches!(closing(&editor, cx), Closing::Warned(_)));

    // Gelingt es danach doch, ist nichts zu verwerfen.
    fs::remove_file(&path).unwrap();
    save("a", crop(0, 0, 13, 13), cx);
    cx.run_until_parked();
    assert_eq!(closing(&editor, cx), Closing::No);
    assert!(window.debug_bounds("edits-error").is_none());
    assert!(window.simulate_close());
}

#[gpui::test]
fn zoom_keys_and_scrolling_move_the_view(cx: &mut TestAppContext) {
    let _library = start(&[("a", 3000, 1000)], cx);
    let (editor, mut window) = open("a", cx);
    let zoom = |cx: &TestAppContext| editor.read_with(cx, |editor, _| editor.view.zoom());
    let fitted = zoom(cx);
    assert!((0.5..0.75).contains(&fitted));
    window.simulate_keystrokes("cmd-+ cmd-=");
    assert_eq!(zoom(cx), 1.);
    let left =
        |cx: &TestAppContext| editor.read_with(cx, |editor, _| editor.view.to_window(at(0., 0.)).x);
    let before = left(cx);
    let middle: Point<Pixels> = point(px(500.), px(300.));
    window.simulate_event(ScrollEvent {
        position: middle,
        delta: ScrollDelta::Pixels(point(px(-40.), px(0.))),
        ..Default::default()
    });
    assert_eq!(left(cx) - before, px(-40.));
    window.simulate_keystrokes("cmd--");
    assert_eq!(zoom(cx), 0.75);
    window.simulate_keystrokes("cmd-0");
    window.simulate_resize(size(px(700.), px(500.)));
    assert!((zoom(cx) - 1336. / 3000.).abs() < 1e-6, "bleibt eingepasst");
}

#[gpui::test]
fn saved_state_is_shown_with_its_crop_inside_the_image(cx: &mut TestAppContext) {
    let _library = start(&[("a", 400, 300)], cx);
    let edits = Edits {
        crop: Some(pixel_rect(100, 50, 200, 100)),
        ..objects(vec![frame(120., 60., 30., 30.)])
    };
    save("a", edits.clone(), cx);
    cx.run_until_parked();
    // Eine andere App hat das Original verkleinert.
    RgbaImage::new(150, 300)
        .save(entry("a", cx).original_path())
        .unwrap();
    let (editor, _window) = open("a", cx);
    let visible = |cx: &TestAppContext| editor.read_with(cx, |e, _| e.view.visible(0));
    let area = |x0, y0, x1, y1| Area { x0, y0, x1, y1 };
    assert_eq!(visible(cx), area(100, 50, 150, 150));
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.edits.objects, edits.objects);
        assert_eq!(editor.layers.sprites().count(), 1);
    });
    save("a", crop(0, 0, 60, 40), cx);
    cx.run_until_parked();
    assert_eq!(visible(cx), area(0, 0, 60, 40));
    assert_eq!(editor.read_with(cx, |e, _| e.layers.sprites().count()), 0);
}

/// Der letzte Versuch ist gescheitert, bevor der Editor aufging.
#[gpui::test]
fn unsaved_state_does_not_hide_the_saved_one(cx: &mut TestAppContext) {
    let _library = start(&[("a", 40, 30)], cx);
    save("a", crop(0, 0, 20, 20), cx);
    cx.run_until_parked();
    fail_to_save("a", cx);
    let (editor, _window) = open("a", cx);
    let shown = editor.read_with(cx, |editor, _| editor.edits.clone());
    assert_eq!(shown, crop(0, 0, 20, 20));
}

#[gpui::test]
fn replaced_and_closed_images_are_released(cx: &mut TestAppContext) {
    let _library = start(&[("a", 400, 300), ("b", 40, 30)], cx);
    save("a", objects(vec![frame(10., 10., 50., 50.)]), cx);
    cx.run_until_parked();
    let (editor, mut window) = open("a", cx);
    let (_other, _) = open("b", cx);
    let images = |cx: &TestAppContext| -> Vec<Weak<RenderImage>> {
        editor.read_with(cx, |editor, _| {
            let layers = editor.layers.sprites().map(|(_, image)| image);
            let original = editor.original().into_iter().flat_map(Original::images);
            layers.chain(original).map(|i| Arc::downgrade(&i)).collect()
        })
    };
    let first = images(cx);
    assert_eq!(first.len(), 2);
    window.simulate_keystrokes("cmd-+ cmd-+");
    assert!(first[0].upgrade().is_none());
    assert!(first[1].upgrade().is_some());
    let last = images(cx);
    drop(editor);
    window.simulate_keystrokes("cmd-w");
    cx.run_until_parked();
    assert!(last.iter().all(|image| image.upgrade().is_none()));
}

// ---- Werkzeuge. Bei 100 % und Faktor 2 sind zwei Bildpixel ein Fensterpunkt.

fn arrow(from: (f64, f64), to: (f64, f64)) -> Object {
    Object {
        shape: Shape::Arrow {
            from: at(from.0, from.1),
            to: at(to.0, to.1),
            line: 3.,
        },
        color: Color::Red,
    }
}

fn text(x: f64, y: f64, text: &str) -> Object {
    Object {
        shape: Shape::Text {
            at: at(x, y),
            text: text.into(),
            size: 20.,
        },
        color: Color::Red,
    }
}

/// Ein offener Editor mit „a“, 400 × 300 Pixel groß.
struct Bench {
    library: Library,
    editor: Entity<EditorWindow>,
    window: VisualTestContext,
}

fn bench(start_with: Vec<Object>, cx: &mut TestAppContext) -> Bench {
    let library = start(&[("a", 400, 300), ("b", 40, 30)], cx);
    if !start_with.is_empty() {
        save("a", objects(start_with), cx);
        cx.run_until_parked();
    }
    let (editor, window) = open("a", cx);
    assert_eq!(editor.read_with(cx, |editor, _| editor.view.zoom()), 1.);
    Bench {
        library,
        editor,
        window,
    }
}

const LEFT: MouseButton = MouseButton::Left;

impl Bench {
    fn place(&mut self, (x, y): (f64, f64)) -> Point<Pixels> {
        self.editor
            .read_with(&self.window, |editor, _| editor.view.to_window(at(x, y)))
    }

    fn down(&mut self, place: (f64, f64)) {
        let place = self.place(place);
        self.window
            .simulate_mouse_down(place, LEFT, Modifiers::none());
    }

    fn drag_to(&mut self, place: (f64, f64), modifiers: Modifiers) {
        let place = self.place(place);
        self.window.simulate_mouse_move(place, LEFT, modifiers);
    }

    fn up(&mut self, place: (f64, f64), modifiers: Modifiers) {
        let place = self.place(place);
        self.window.simulate_mouse_up(place, LEFT, modifiers);
    }

    fn drag_with(&mut self, from: (f64, f64), to: (f64, f64), modifiers: Modifiers) {
        self.down(from);
        self.drag_to(((from.0 + to.0) / 2., (from.1 + to.1) / 2.), modifiers);
        self.drag_to(to, modifiers);
        self.up(to, modifiers);
    }

    fn drag(&mut self, from: (f64, f64), to: (f64, f64)) {
        self.drag_with(from, to, Modifiers::none());
    }

    fn click(&mut self, place: (f64, f64)) {
        self.down(place);
        self.up(place, Modifiers::none());
    }

    fn press(&mut self, control: &'static str) {
        let place = self.window.debug_bounds(control).expect(control).center();
        self.window.simulate_click(place, Modifiers::none());
    }

    fn keys(&mut self, keys: &str) {
        self.window.simulate_keystrokes(keys);
    }

    /// Wie eine gehaltene Taste: der erste Druck und `repeats` Wiederholungen.
    fn hold(&mut self, key: &'static str, repeats: usize) {
        for index in 0..=repeats {
            self.window.simulate_event(gpui::KeyDownEvent {
                keystroke: gpui::Keystroke::parse(key).unwrap(),
                is_held: index > 0,
                prefer_character_input: false,
            });
        }
    }

    /// Die Objekte im Model, also das Gespeicherte.
    fn saved(&mut self) -> Vec<Object> {
        let edits = entry("a", &mut self.window).edits;
        edits.unwrap_or_default().objects
    }

    fn rect(&mut self, index: usize) -> Rect {
        match self.saved()[index].shape {
            Shape::Rect { rect, .. } => rect,
            _ => panic!("kein Rechteck"),
        }
    }

    fn state(&self) -> (Tool, Option<usize>) {
        self.editor
            .read_with(&self.window, |editor, _| (editor.tool, editor.selected))
    }

    fn settings(&self) -> Settings {
        self.window.read(|cx| AppState::settings(cx).clone())
    }

    fn marks(&mut self) -> usize {
        self.editor
            .read_with(&self.window, |editor, cx| editor.marks(cx).len())
    }

    fn error(&self) -> Option<SharedString> {
        self.editor.read_with(&self.window, |editor, cx| {
            editor.model.read(cx).edits_error(&editor.id).cloned()
        })
    }
}

fn area_of(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { x, y, w, h }
}

#[gpui::test]
fn drawn_rect_is_saved_selected_and_ends_the_tool(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.keys("r");
    assert_eq!(bench.state(), (Tool::Rect, None));
    bench.drag((50.4, 40.), (150., 120.));
    assert_eq!(bench.saved(), [frame(50., 40., 100., 80.)]);
    assert_eq!(bench.state(), (Tool::Select, Some(0)));
    assert_eq!(bench.marks(), 9, "Rahmen und acht Griffe");
    let on_disk = bench.library.store.load().unwrap().entries;
    let on_disk = on_disk.into_iter().find(|e| e.meta.name == "a").unwrap();
    assert_eq!(
        on_disk.edits,
        Some(objects(vec![frame(50., 40., 100., 80.)]))
    );

    // Auch nach links oben und über den Bildrand.
    bench.keys("r");
    bench.drag((90., 60.), (-10., -6.));
    assert_eq!(bench.rect(1), area_of(-10., -6., 100., 66.));
    assert_eq!(bench.state(), (Tool::Select, Some(1)));
}

#[gpui::test]
fn shift_draws_squares_and_arrows_in_steps(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.keys("r");
    bench.drag_with((200., 200.), (150., 180.), Modifiers::shift());
    assert_eq!(bench.rect(0), area_of(150., 150., 50., 50.));
    bench.keys("p");
    bench.drag_with((50., 50.), (150., 56.), Modifiers::shift());
    let Shape::Arrow { from, to, line } = bench.saved()[1].shape else {
        panic!("kein Pfeil");
    };
    assert_eq!((from, line), (at(50., 50.), 3.));
    assert_near(to, (50. + 100f64.hypot(6.), 50.));
    assert_eq!(bench.state(), (Tool::Select, Some(1)));
    assert_eq!(bench.marks(), 2);

    bench.keys("p");
    bench.drag((31., 41.), (60., 91.));
    assert_eq!(bench.saved()[2], arrow((31., 41.), (60., 91.)));
}

/// Die Maus steht dabei still.
#[gpui::test]
fn shift_counts_at_once_during_a_drag(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.keys("r");
    bench.down((100., 100.));
    bench.drag_to((150., 120.), Modifiers::none());
    bench.window.simulate_modifiers_change(Modifiers::shift());
    let shown = |bench: &Bench| {
        let editor = &bench.editor;
        editor.read_with(&bench.window, |editor, _| editor.shown_objects())
    };
    assert_eq!(shown(&bench), [frame(100., 100., 50., 50.)]);
    bench.window.simulate_modifiers_change(Modifiers::none());
    assert_eq!(shown(&bench), [frame(100., 100., 50., 20.)]);
}

#[gpui::test]
fn click_without_dragging_creates_nothing(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    for (key, tool) in [("r", Tool::Rect), ("p", Tool::Arrow)] {
        bench.keys(key);
        bench.click((100., 100.));
        bench.drag((100., 100.), (105., 100.));
        // Weit weg und wieder zurück.
        bench.down((100., 100.));
        bench.drag_to((200., 200.), Modifiers::none());
        bench.up((100., 101.), Modifiers::none());
        assert_eq!(bench.saved(), []);
        assert_eq!(bench.state(), (tool, None));
    }
    bench.drag((100., 100.), (106., 100.));
    assert_eq!(bench.saved().len(), 1, "3 Punkte genügen");
}

#[gpui::test]
fn click_selects_the_topmost_object_at_its_line(cx: &mut TestAppContext) {
    let mut bench = bench(
        vec![
            frame(50., 50., 200., 200.),
            frame(50., 50., 100., 100.),
            text(160., 160., "Text"),
        ],
        cx,
    );
    bench.click((50., 100.));
    assert_eq!(bench.state().1, Some(1));
    bench.click((100., 80.));
    assert_eq!(bench.state().1, None, "innen ist frei");
    assert_eq!(bench.marks(), 0);
    // Halbe Linie 3, dazu 6 Punkte, also 12 Pixel.
    bench.click((250. + 14., 200.));
    assert_eq!(bench.state().1, Some(0));
    bench.click((250. + 17., 200.));
    assert_eq!(bench.state().1, None);
    bench.click((170., 175.));
    assert_eq!(bench.state().1, Some(2));
    assert_eq!(bench.marks(), 1, "Text hat nur einen Rahmen");
    bench.click((350., 20.));
    assert_eq!(bench.state().1, None);
    let untouched = bench
        .editor
        .update(&mut bench.window, |e, _| e.history.undo());
    assert!(!untouched, "Auswählen ist kein Schritt");
}

#[gpui::test]
fn dragging_moves_rects_by_whole_pixels_and_others_freely(cx: &mut TestAppContext) {
    let mut bench = bench(
        vec![
            frame(50.3, 50., 100., 60.),
            arrow((200., 50.), (300., 50.)),
            text(200., 200., "Text"),
        ],
        cx,
    );
    bench.drag((100., 50.), (110.4, 71.6));
    assert_eq!(bench.rect(0), area_of(60., 72., 100., 60.));
    assert_eq!(bench.state(), (Tool::Select, Some(0)));
    bench.drag((250., 50.), (250.5, 60.5));
    let moved = arrow((200.5, 60.5), (300.5, 60.5));
    assert_eq!(
        edit::shift(&moved, &bench.saved()[1]).map(|by| by.x.abs() < 0.01),
        Some(true)
    );
    bench.drag((210., 210.), (230., 190.));
    let Shape::Text { at, .. } = bench.saved()[2].shape else {
        panic!("kein Text");
    };
    assert_near(at, (220., 180.));
}

#[gpui::test]
fn small_movement_while_selecting_moves_nothing(cx: &mut TestAppContext) {
    let start = vec![frame(50.3, 50., 100., 60.)];
    let mut bench = bench(start.clone(), cx);
    bench.drag((80., 50.), (84., 52.));
    assert_eq!(bench.saved(), start);
    // Einmal weit genug, zählt danach auch ein kleiner Weg.
    bench.down((80., 50.));
    bench.drag_to((100., 50.), Modifiers::none());
    bench.up((82., 50.), Modifiers::none());
    assert_eq!(bench.rect(0), area_of(52., 50., 100., 60.));
}

#[gpui::test]
fn handles_resize_and_come_before_objects(cx: &mut TestAppContext) {
    let mut bench = bench(
        vec![
            frame(100., 100., 100., 80.),
            // Liegt genau unter dem Griff rechts unten, und darüber.
            frame(200., 180., 60., 60.),
        ],
        cx,
    );
    bench.click((100., 120.));
    assert_eq!(bench.state().1, Some(0));
    // Neben der Mitte angefasst springt der Griff nicht zur Maus.
    bench.drag((204., 186.), (224., 216.));
    assert_eq!(bench.rect(0), area_of(100., 100., 120., 110.));
    assert_eq!(bench.rect(1), area_of(200., 180., 60., 60.));

    bench.drag((160., 100.), (190., 90.));
    assert_eq!(bench.rect(0), area_of(100., 90., 120., 120.), "nur oben");
    bench.drag_with((220., 210.), (260., 211.), Modifiers::shift());
    assert_eq!(bench.rect(0), area_of(100., 90., 160., 160.));
    bench.drag((100., 90.), (300., 270.));
    assert_eq!(bench.rect(0), area_of(260., 250., 40., 20.), "über Kreuz");
    assert_eq!(bench.state().1, Some(0));
}

#[gpui::test]
fn arrow_handles_move_one_end(cx: &mut TestAppContext) {
    let mut bench = bench(vec![arrow((50., 50.), (150., 50.))], cx);
    bench.click((100., 50.));
    bench.drag((150., 50.), (160., 91.));
    assert_eq!(bench.saved(), [arrow((50., 50.), (160., 91.))]);
    bench.drag_with((50., 50.), (158., 20.), Modifiers::shift());
    let Shape::Arrow { from, to, .. } = bench.saved()[0].shape else {
        panic!("kein Pfeil");
    };
    assert_eq!(to, at(160., 91.));
    assert_near(from, (160., 91. - 2f64.hypot(71.)));
}

#[gpui::test]
fn nothing_is_saved_during_a_drag_and_the_drag_is_one_step(cx: &mut TestAppContext) {
    let start = vec![frame(50., 50., 100., 60.)];
    let mut bench = bench(start.clone(), cx);
    let asked = |bench: &Bench| {
        bench.editor.read_with(&bench.window, |editor, cx| {
            editor.model.read(cx).edits_asked(&editor.id)
        })
    };
    let before = asked(&bench);
    bench.down((100., 50.));
    for x in 1..30 {
        bench.drag_to((100. + f64::from(x), 50.), Modifiers::none());
    }
    assert_eq!(asked(&bench), before);
    assert_eq!(bench.saved(), start);
    bench.up((130., 50.), Modifiers::none());
    assert_eq!(asked(&bench), before + 1);
    assert_eq!(bench.rect(0).x, 80.);
    bench.keys("cmd-z");
    assert_eq!(bench.saved(), start);
}

#[gpui::test]
fn moving_keeps_the_image_and_resizing_redraws_only_one(cx: &mut TestAppContext) {
    let mut bench = bench(
        vec![frame(20., 20., 50., 50.), frame(150., 50., 100., 60.)],
        cx,
    );
    let images = |bench: &Bench| {
        bench
            .editor
            .read_with(&bench.window, |editor, _| layer_images(&editor.layers))
    };
    let before = images(&bench);
    bench.down((200., 50.));
    bench.drag_to((220., 70.), Modifiers::none());
    assert_eq!(images(&bench), before);
    bench.up((220., 70.), Modifiers::none());
    assert_eq!(images(&bench), before);
    bench.down((170., 70.));
    bench.drag_to((180., 90.), Modifiers::none());
    let resized = images(&bench);
    assert_eq!(resized[0], before[0]);
    assert_ne!(resized[1], before[1]);
    bench.keys("escape");

    // Bei 75 % liegt ein Bildpixel nicht auf ganzen Gerätepixeln.
    bench.keys("cmd--");
    let before = images(&bench);
    bench.down((20., 30.));
    for x in [30., 31., 45.] {
        bench.drag_to((x, 41.), Modifiers::none());
        assert_eq!(images(&bench), before);
    }
}

#[gpui::test]
fn saving_and_renaming_elsewhere_do_not_disturb_a_drag(cx: &mut TestAppContext) {
    let mut bench = bench(vec![frame(50., 50., 100., 60.)], cx);
    let b = entry("b", cx).id;
    let a = entry("a", cx).id;
    bench.down((100., 50.));
    bench.drag_to((120., 50.), Modifiers::none());
    save("b", crop(0, 0, 12, 12), cx);
    cx.run_until_parked();
    save("a", objects(vec![frame(50., 50., 100., 60.)]), cx);
    cx.run_until_parked();
    cx.update(|cx| {
        AppState::model(cx).update(cx, |model, cx| {
            model.rename(&b, "c", cx).unwrap();
            model.rename(&a, "a", cx).unwrap();
        })
    });
    cx.run_until_parked();
    let shown = bench
        .editor
        .read_with(cx, |editor, _| editor.shown_objects());
    assert_eq!(shown, [frame(70., 50., 100., 60.)]);
    bench.drag_to((130., 50.), Modifiers::none());
    bench.up((130., 50.), Modifiers::none());
    assert_eq!(bench.saved(), [frame(80., 50., 100., 60.)]);

    bench.keys("r");
    bench.down((10., 200.));
    bench.drag_to((60., 250.), Modifiers::none());
    save("a", objects(vec![frame(80., 50., 100., 60.)]), cx);
    cx.run_until_parked();
    bench.up((60., 250.), Modifiers::none());
    assert_eq!(bench.rect(1), area_of(10., 200., 50., 50.));
}

#[gpui::test]
fn releasing_outside_the_window_ends_the_drag(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.keys("r");
    bench.down((100., 100.));
    let outside = point(px(-40.), px(-300.));
    let none = Modifiers::none();
    bench.window.simulate_mouse_move(outside, LEFT, none);
    bench.window.simulate_mouse_up(outside, LEFT, none);
    let drawn = bench.rect(0);
    assert_eq!((drawn.x + drawn.w, drawn.y + drawn.h), (100., 100.));
    bench.window.simulate_mouse_move(px_point(300.), None, none);
    assert_eq!(bench.rect(0), drawn);

    // Kommt das Loslassen nie an, endet das Ziehen mit der nächsten Bewegung.
    bench.keys("r");
    bench.down((200., 100.));
    bench.drag_to((250., 150.), none);
    bench.window.simulate_mouse_move(px_point(300.), None, none);
    assert_eq!(bench.rect(1), area_of(200., 100., 50., 50.));
    assert_eq!(bench.state(), (Tool::Select, Some(1)));
}

fn px_point(at: f32) -> Point<Pixels> {
    point(px(at), px(at))
}

/// Über der Leiste losgelassen zählt genauso und drückt dort keinen Knopf.
#[gpui::test]
fn releasing_over_the_toolbar_ends_the_drag(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.keys("r");
    bench.down((100., 100.));
    let button = bench.window.debug_bounds("tool-arrow").unwrap().center();
    let none = Modifiers::none();
    bench.window.simulate_mouse_move(button, LEFT, none);
    bench.window.simulate_mouse_up(button, LEFT, none);
    assert_eq!(bench.saved().len(), 1);
    assert_eq!(bench.state(), (Tool::Select, Some(0)));
}

#[gpui::test]
fn scrolling_and_zooming_during_a_drag_keep_it_under_the_mouse(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.keys("cmd-+ cmd-+ cmd-+ cmd-+ r");
    assert_eq!(
        bench.editor.read_with(cx, |editor, _| editor.view.zoom()),
        8.
    );
    bench.down((200., 150.));
    bench.drag_to((220., 160.), Modifiers::none());
    let place = bench.place((220., 160.));
    bench.window.simulate_event(ScrollEvent {
        position: place,
        delta: ScrollDelta::Pixels(point(px(-40.), px(0.))),
        ..Default::default()
    });
    // 40 Punkte sind 80 Gerätepixel und bei 800 % 10 Bildpixel.
    let shown = bench
        .editor
        .read_with(cx, |editor, _| editor.shown_objects());
    assert_eq!(shown, [frame(200., 150., 30., 10.)]);
    bench
        .window
        .simulate_mouse_up(place, LEFT, Modifiers::none());
    assert_eq!(bench.rect(0), area_of(200., 150., 30., 10.));
}

#[gpui::test]
fn keys_delete_and_move_the_selected_object(cx: &mut TestAppContext) {
    let mut bench = bench(
        vec![frame(50., 50., 100., 60.), arrow((200.5, 50.), (300., 50.))],
        cx,
    );
    bench.keys("right backspace");
    assert_eq!(bench.saved().len(), 2, "nichts ist markiert");
    bench.click((250., 50.));
    bench.keys("right down");
    assert_eq!(bench.saved()[1], arrow((201.5, 51.), (301., 51.)));
    bench.keys("shift-left shift-up");
    assert_eq!(bench.saved()[1], arrow((191.5, 41.), (291., 41.)));
    bench.keys("cmd-right alt-right ctrl-right");
    assert_eq!(bench.saved()[1], arrow((191.5, 41.), (291., 41.)));
    bench.keys("backspace");
    assert_eq!(bench.saved(), [frame(50., 50., 100., 60.)]);
    assert_eq!(bench.state().1, None);
    bench.click((100., 50.));
    bench.keys("delete");
    assert_eq!(bench.saved(), []);
}

#[gpui::test]
fn held_arrow_key_is_one_step(cx: &mut TestAppContext) {
    let mut bench = bench(vec![frame(50., 50., 100., 60.)], cx);
    bench.click((100., 50.));
    bench.hold("right", 5);
    assert_eq!(bench.rect(0).x, 56.);
    bench.hold("right", 3);
    bench.hold("down", 2);
    assert_eq!((bench.rect(0).x, bench.rect(0).y), (60., 53.));
    bench.keys("cmd-z");
    assert_eq!((bench.rect(0).x, bench.rect(0).y), (60., 50.));
    bench.keys("cmd-z");
    assert_eq!(bench.rect(0).x, 56.);
    bench.keys("cmd-z");
    assert_eq!(bench.rect(0).x, 50.);
    bench.keys("cmd-shift-z cmd-shift-z cmd-shift-z cmd-shift-z");
    assert_eq!((bench.rect(0).x, bench.rect(0).y), (60., 53.));
}

/// Eine Änderung mitten im Halten gehört nicht zum selben Schritt.
#[gpui::test]
fn held_arrow_key_does_not_swallow_another_step(cx: &mut TestAppContext) {
    let mut bench = bench(vec![frame(50., 50., 100., 60.)], cx);
    bench.click((100., 50.));
    bench.hold("right", 2);
    bench.press("color-blue");
    bench.window.simulate_event(gpui::KeyDownEvent {
        keystroke: gpui::Keystroke::parse("right").unwrap(),
        is_held: true,
        prefer_character_input: false,
    });
    assert_eq!(bench.rect(0).x, 54.);
    bench.keys("cmd-z");
    assert_eq!(bench.rect(0).x, 53.);
    assert_eq!(bench.saved()[0].color, Color::Blue);
}

#[gpui::test]
fn escape_ends_drag_then_tool_then_selection(cx: &mut TestAppContext) {
    let start = vec![frame(50., 50., 100., 60.)];
    let mut bench = bench(start.clone(), cx);
    bench.click((100., 50.));
    bench.keys("r");
    bench.down((200., 200.));
    bench.drag_to((250., 250.), Modifiers::none());
    bench.keys("escape");
    bench.drag_to((260., 260.), Modifiers::none());
    bench.up((260., 260.), Modifiers::none());
    assert_eq!(bench.saved(), start);
    assert_eq!(bench.state(), (Tool::Rect, Some(0)));
    bench.keys("escape");
    assert_eq!(bench.state(), (Tool::Select, Some(0)));
    bench.keys("escape");
    assert_eq!(bench.state(), (Tool::Select, None));
    bench.keys("escape");
    assert_eq!(cx.windows().len(), 1);

    bench.down((100., 50.));
    bench.drag_to((150., 90.), Modifiers::none());
    bench.keys("escape");
    bench.up((150., 90.), Modifiers::none());
    assert_eq!(bench.saved(), start);
    assert_eq!(bench.state(), (Tool::Select, Some(0)));
}

#[gpui::test]
fn undo_goes_back_to_the_opened_state_and_saves_each_step(cx: &mut TestAppContext) {
    let first = frame(50., 50., 100., 60.);
    let mut bench = bench(vec![first.clone()], cx);
    bench.keys("cmd-z");
    assert_eq!(
        bench.saved(),
        slice::from_ref(&first),
        "älter geht es nicht"
    );
    bench.keys("p");
    bench.drag((200., 200.), (250., 250.));
    bench.click((100., 50.));
    bench.keys("backspace");
    let second = arrow((200., 200.), (250., 250.));
    assert_eq!(bench.saved(), slice::from_ref(&second));
    bench.keys("cmd-z");
    assert_eq!(bench.saved(), [first.clone(), second.clone()]);
    bench.click((225., 225.));
    bench.keys("cmd-z");
    assert_eq!(bench.saved(), slice::from_ref(&first));
    assert_eq!(bench.state().1, None, "das Markierte gibt es nicht mehr");
    bench.keys("backspace cmd-shift-z cmd-shift-z");
    assert_eq!(bench.saved(), [second]);

    // Alles weg heißt auch: keine Dateien.
    bench.click((225., 225.));
    bench.keys("backspace");
    assert_eq!(entry("a", cx).edits, None);
    assert!(!entry("a", cx).dir.join(EDITS_FILE).exists());
    // Ein neuer Schritt beendet das Wiederholen.
    bench.keys("cmd-z r");
    bench.drag((10., 10.), (40., 40.));
    let now = bench.saved();
    bench.keys("cmd-shift-z");
    assert_eq!(bench.saved(), now);
}

#[gpui::test]
fn changes_are_ignored_during_a_drag(cx: &mut TestAppContext) {
    let start = vec![frame(50., 50., 100., 60.), frame(200., 50., 50., 50.)];
    let mut bench = bench(start.clone(), cx);
    bench.click((225., 50.));
    bench.keys("right");
    bench.down((100., 50.));
    bench.drag_to((110., 50.), Modifiers::none());
    bench.keys("cmd-z backspace right r");
    bench.up((110., 50.), Modifiers::none());
    assert_eq!(
        bench.saved(),
        [frame(60., 50., 100., 60.), frame(201., 50., 50., 50.)]
    );
    assert_eq!(bench.state(), (Tool::Select, Some(0)));

    bench.down((80., 50.));
    bench.drag_to((90., 50.), Modifiers::none());
    bench.keys("r escape");
    assert_eq!(bench.state(), (Tool::Select, Some(0)));
}

#[gpui::test]
fn property_changes_the_selected_object_and_the_remembered_value(cx: &mut TestAppContext) {
    let start = vec![frame(50., 50., 100., 60.), arrow((200., 50.), (300., 50.))];
    let mut bench = bench(start.clone(), cx);
    bench.press("color-blue");
    bench.press("line-5");
    assert_eq!(bench.saved(), start, "nichts ist markiert");
    let settings = bench.settings();
    assert_eq!((settings.edit_color, settings.edit_line), (Color::Blue, 5.));

    bench.click((250., 50.));
    bench.press("color-green");
    bench.press("line-8");
    let Object { shape, color } = bench.saved()[1].clone();
    assert!(matches!(shape, Shape::Arrow { line: 8., .. }));
    assert_eq!(color, Color::Green);
    assert_eq!(bench.saved()[0], start[0]);
    bench.keys("cmd-z cmd-z");
    assert_eq!(bench.saved(), start);
    assert_eq!(bench.state().1, Some(1));
    let settings = bench.settings();
    assert_eq!(
        (settings.edit_color, settings.edit_line),
        (Color::Green, 8.)
    );

    // Neues bekommt die gemerkten Werte, auch in einem anderen Fenster.
    let (_, mut other) = open("b", cx);
    other.simulate_keystrokes("r");
    let middle = other.debug_bounds("canvas").unwrap().center();
    let none = Modifiers::none();
    other.simulate_mouse_down(middle, LEFT, none);
    other.simulate_mouse_up(middle + px_point(30.), LEFT, none);
    let drawn = entry("b", cx).edits.unwrap().objects.remove(0);
    assert_eq!(drawn.color, Color::Green);
    assert!(matches!(drawn.shape, Shape::Rect { line: 8., .. }));
    let (on_disk, _) = Settings::load(&bench.library._dir.path().join(".settings.json"));
    assert_eq!((on_disk.edit_color, on_disk.edit_line), (Color::Green, 8.));
}

#[gpui::test]
fn text_objects_can_be_changed_but_not_created(cx: &mut TestAppContext) {
    let mut bench = bench(vec![text(100., 100., "Text")], cx);
    bench.click((110., 115.));
    assert!(bench.window.debug_bounds("line-3").is_none());
    bench.press("size-40");
    bench.press("color-white");
    bench.keys("right");
    let changed = Object {
        shape: Shape::Text {
            at: at(101., 100.),
            text: "Text".into(),
            size: 40.,
        },
        color: Color::White,
    };
    assert_eq!(bench.saved(), [changed]);
    assert_eq!(bench.settings().edit_text_size, 40.);
    assert_eq!(bench.settings().edit_line, 3.);

    bench.keys("escape");
    for _ in 0..2 {
        bench.press("tool-text");
        bench.press("tool-crop");
        bench.keys("t z");
        assert_eq!(bench.state().0, Tool::Select);
    }
    bench.keys("p");
    assert_eq!(bench.state().0, Tool::Arrow);
    bench.keys("t z");
    assert_eq!(bench.state().0, Tool::Arrow);
    bench.press("tool-rect");
    assert_eq!(bench.state().0, Tool::Rect);
    bench.keys("a");
    assert_eq!(bench.state().0, Tool::Select);
}

/// Faktor 1, damit eine Linie auch eine ungerade Zahl von Pixeln breit ist.
#[gpui::test]
fn lines_cover_whole_pixels_after_every_change(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.editor.update(cx, |editor, _| editor.factor = 1.);
    bench.keys("r");
    bench.drag((50.5, 40.), (150.5, 120.));
    assert_eq!(bench.rect(0), area_of(50.5, 39.5, 100., 80.));
    bench.press("line-2");
    assert_eq!(bench.rect(0), area_of(51., 40., 100., 80.));
    bench.press("line-3");
    assert_eq!(bench.rect(0), area_of(50.5, 39.5, 100., 80.));
    bench.drag((80., 39.5), (91., 44.5));
    assert_eq!(bench.rect(0), area_of(61.5, 44.5, 100., 80.));
    bench.drag((161.5, 124.5), (170., 130.));
    assert_eq!(bench.rect(0), area_of(61.5, 44.5, 108., 85.));
    bench.keys("shift-right");
    assert_eq!(bench.rect(0).x, 71.5);
}

#[gpui::test]
fn change_while_quitting_is_refused_and_says_why(cx: &mut TestAppContext) {
    let mut bench = bench(vec![frame(50., 50., 100., 60.)], cx);
    bench.click((100., 50.));
    let jobs = cx.read(|cx| AppState::model(cx).read(cx).jobs().clone());
    jobs.close();
    bench.keys("right");
    assert_eq!(bench.error(), Some(strings::EDITS_WHILE_QUITTING.into()));
    assert!(bench.window.debug_bounds("edits-error").is_some());
    assert_eq!(bench.rect(0).x, 50., "nicht gespeichert");
    jobs.reopen();
    bench.keys("cmd-z");
    assert_eq!(bench.error(), None, "auch Rückgängig speichert");
    assert!(bench.window.debug_bounds("edits-error").is_none());
}

#[gpui::test]
fn closing_during_a_drag_keeps_it(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.keys("r");
    bench.down((100., 100.));
    bench.drag_to((150., 150.), Modifiers::none());
    bench.keys("cmd-w");
    assert_eq!(cx.windows().len(), 0);
    assert_eq!(bench.saved(), [frame(100., 100., 50., 50.)]);
}

/// Eine andere App hat das Original verkleinert, der Zuschnitt ist begrenzt. Ein
/// Schritt danach behält ihn so.
#[gpui::test]
fn state_adopted_from_disk_is_no_step(cx: &mut TestAppContext) {
    let mut bench = bench(vec![frame(50., 50., 100., 60.)], cx);
    let adopted = Edits {
        crop: Some(pixel_rect(0, 0, 300, 200)),
        ..objects(vec![frame(50., 50., 100., 60.)])
    };
    save("a", adopted.clone(), cx);
    cx.run_until_parked();
    bench.click((100., 50.));
    bench.keys("right cmd-z cmd-z");
    assert_eq!(entry("a", cx).edits, Some(adopted));
}
