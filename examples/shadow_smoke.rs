//! Handprobe für Fensteraufnahmen mit Schatten. Öffnet ein eigenes Fenster
//! (400×300 Punkte, blau mit 1-Punkt-Linien), nimmt nur dieses Fenster ohne und
//! mit Schatten auf, misst die Pixel, schließt das Fenster und endet, spätestens
//! nach 10 Sekunden. Nimmt nie einen Monitor oder ein fremdes Fenster auf.
//! Bilder liegen in `target/smoke/`.
//!
//!     PATH=$HOME/.cargo/bin:$PATH cargo run --example shadow_smoke
//!
//! Erwartet: Mit Schatten liegen die Fensterpixel unverändert (gleiche Größe,
//! gleiche Pixel wie ohne Schatten) im Bild, der Schatten ist ganz enthalten und
//! das Bild hat keinen leeren Rand.

use std::path::Path;
use std::process::{ExitCode, exit};
use std::time::Duration;

use gpui::{App, Bounds, WindowBounds, WindowOptions, div, prelude::*, px, rgb, size};
use image::RgbaImage;
use rustndrag::capture::CaptureBackend;
use rustndrag::capture::macos::{MacBackend, own_window_number};

const TIME_LIMIT: Duration = Duration::from_secs(10);
const STRIPES: u32 = 40;
/// Breite des Randes, der beim Vergleich ausgelassen wird, in Pixeln.
const EDGE: u32 = 3;
/// Kantenlänge der abgerundeten Ecken, die beim Vergleich ausgelassen werden.
const CORNER: u32 = 32;
const STRIPE_YELLOW: [u8; 4] = [255, 255, 0, 255];

struct Pattern;

impl Render for Pattern {
    fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        // Gelbe 1-Punkt-Linien alle 10 Punkte: Skalierung macht sie unscharf.
        let mut root = div().size_full().bg(rgb(0x2060c0)).relative();
        for i in 0..STRIPES {
            root = root.child(
                div()
                    .absolute()
                    .left(px(i as f32 * 10.))
                    .top(px(0.))
                    .w(px(1.))
                    .h_full()
                    .bg(rgb(0xffff00)),
            );
        }
        root
    }
}

fn main() -> ExitCode {
    if !MacBackend::new().has_permission() {
        eprintln!("Berechtigung „Bildschirmaufnahme“ fehlt, Abbruch.");
        return ExitCode::FAILURE;
    }
    // Eigener Thread, damit die Notbremse auch bei blockiertem Haupt-Thread greift.
    std::thread::spawn(|| {
        std::thread::sleep(TIME_LIMIT);
        eprintln!("Abbruch nach {} Sekunden", TIME_LIMIT.as_secs());
        exit(2);
    });
    gpui_platform::application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(400.), px(300.)), cx);
        let opened = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_, cx| cx.new(|_| Pattern),
        );
        cx.spawn(async move |cx| {
            let outcome = async {
                let handle = opened.await.map_err(|e| e.to_string())?;
                // Dem Fenster Zeit geben, auf den Bildschirm zu kommen.
                cx.background_executor()
                    .timer(Duration::from_millis(1000))
                    .await;
                let id = cx
                    .update(|cx| handle.update(cx, |_, window, _| own_window_number(window)))
                    .map_err(|e| e.to_string())??;
                let result = cx
                    .background_executor()
                    .spawn(async move { measure(id) })
                    .await;
                // Fenster schließen, bevor die App endet.
                let closed = cx.update(|cx| {
                    handle
                        .update(cx, |_, window, _| window.remove_window())
                        .map_err(|e| e.to_string())
                });
                result.and(closed)
            }
            .await;
            let code = match outcome {
                Ok(()) => 0,
                Err(message) => {
                    eprintln!("FEHLER: {message}");
                    1
                }
            };
            cx.update(|cx| cx.quit());
            if code != 0 {
                exit(code);
            }
        })
        .detach();
    });
    ExitCode::SUCCESS
}

/// Pixelweise Eckdaten: Rahmen der Pixel mit Alpha ab `min_alpha`.
fn bounds(img: &RgbaImage, min_alpha: u8) -> Option<(u32, u32, u32, u32)> {
    let mut found: Option<(u32, u32, u32, u32)> = None;
    for (x, y, p) in img.enumerate_pixels() {
        if p[3] >= min_alpha {
            let b = found.get_or_insert((x, y, x, y));
            *b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
        }
    }
    found
}

fn yellow_in_middle_row(img: &RgbaImage, x0: u32, x1: u32, y: u32) -> u32 {
    (x0..=x1)
        .filter(|&x| img.get_pixel(x, y).0 == STRIPE_YELLOW)
        .count() as u32
}

fn measure(id: u32) -> Result<(), String> {
    let backend = MacBackend::new();
    let off = backend
        .capture_window(id, false, false)
        .map_err(|e| format!("ohne Schatten: {e}"))?;
    let on = backend
        .capture_window(id, false, true)
        .map_err(|e| format!("mit Schatten: {e}"))?;
    let dir = Path::new("target/smoke");
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    off.save(dir.join("shadow_off.png"))
        .map_err(|e| e.to_string())?;
    on.save(dir.join("shadow_on.png"))
        .map_err(|e| e.to_string())?;

    let (ow, oh) = off.dimensions();
    let (w, h) = on.dimensions();
    let solid = bounds(&on, 255).ok_or("mit Schatten: kein deckendes Fenster")?;
    let (sw, sh) = (solid.2 - solid.0 + 1, solid.3 - solid.1 + 1);
    let visible = bounds(&on, 1).ok_or("mit Schatten: Bild leer")?;
    println!("ohne Schatten: {ow}×{oh}");
    println!(
        "mit Schatten:  {w}×{h}, deckendes Fenster {sw}×{sh} ab ({}, {})",
        solid.0, solid.1
    );
    println!(
        "Schatten: links {}, oben {}, rechts {}, unten {} Pixel",
        solid.0,
        solid.1,
        w - 1 - solid.2,
        h - 1 - solid.3
    );

    // Fensterpixel gegen die Aufnahme ohne Schatten vergleichen. Die äußeren
    // Pixel (Rand, abgerundete Ecken) und feine Helligkeitsunterschiede
    // des Titelbalkens (um 1) zählen nicht.
    let mut mismatches = 0u32;
    if (sw, sh) == (ow, oh) {
        for y in EDGE..oh - EDGE {
            for x in EDGE..ow - EDGE {
                let in_corner =
                    (x < CORNER || x >= ow - CORNER) && (y < CORNER || y >= oh - CORNER);
                if in_corner {
                    continue;
                }
                let a = off.get_pixel(x, y).0;
                let b = on.get_pixel(solid.0 + x, solid.1 + y).0;
                if a.iter().zip(b).any(|(&a, b)| a.abs_diff(b) > 2) {
                    mismatches += 1;
                }
            }
        }
    }
    let mid = oh / 2;
    let yellow_off = yellow_in_middle_row(&off, EDGE, ow - 1 - EDGE, mid);
    let yellow_on = yellow_in_middle_row(&on, solid.0 + EDGE, solid.2 - EDGE, solid.1 + mid);
    println!(
        "gelbe Pixel in der Mittelzeile ohne Rand (erwartet {}): ohne {yellow_off}, mit {yellow_on}",
        (STRIPES - 1) * 2
    );
    println!(
        "abweichende Fensterpixel (Toleranz 2, ohne {EDGE} Pixel Rand und Ecken): {mismatches}"
    );
    println!(
        "Rand ohne Sichtbares: {}",
        if visible == (0, 0, w - 1, h - 1) {
            "keiner"
        } else {
            "VORHANDEN"
        }
    );

    let mut failures = Vec::new();
    if (sw, sh) != (ow, oh) {
        failures.push(format!("Fenster mit Schatten {sw}×{sh}, ohne {ow}×{oh}"));
    }
    if yellow_off != (STRIPES - 1) * 2 || yellow_on != yellow_off {
        failures.push(format!(
            "Linien nicht scharf: {yellow_off} ohne, {yellow_on} mit Schatten"
        ));
    }
    if mismatches != 0 {
        failures.push(format!("{mismatches} Fensterpixel weichen ab"));
    }
    if visible != (0, 0, w - 1, h - 1) {
        failures.push(format!("leerer Rand, sichtbar nur {visible:?}"));
    }
    if solid.0 == 0 || solid.1 == 0 || solid.2 == w - 1 || solid.3 == h - 1 {
        failures.push("kein Schatten an allen vier Seiten".into());
    }
    if failures.is_empty() {
        println!("OK");
        Ok(())
    } else {
        Err(failures.join("; "))
    }
}
