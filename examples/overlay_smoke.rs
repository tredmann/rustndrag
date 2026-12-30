//! Handprobe für das Auswahl-Overlay. Legt sich über alle Monitore, endet mit
//! der Auswahl, mit Esc oder Rechtsklick, und spätestens nach 20 Sekunden.
//! Speichert nichts. Ohne `--real` entsteht auch keine Aufnahme.
//!
//!     PATH=$HOME/.cargo/bin:$PATH cargo run --release --example overlay_smoke -- [Schalter]
//!
//!     --real          echtes Standbild statt erzeugter Bilder
//!     --window        Fenster statt Bereich wählen
//!     --no-dim        nicht abdunkeln
//!     --no-crosshair  kein Fadenkreuz

use std::process::{ExitCode, exit};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{App, AsyncApp};
use image::{Rgba, RgbaImage};
use rustndrag::capture::macos::MacBackend;
use rustndrag::capture::{CaptureFlow, DisplayInfo, Frozen, FrozenDisplay, WindowInfo};
use rustndrag::geometry::RectF;
use rustndrag::library::Store;
use rustndrag::overlay::{OverlayMode, run_overlay};
use rustndrag::settings::Settings;

const TIME_LIMIT: Duration = Duration::from_secs(20);

fn main() -> ExitCode {
    let mut real = false;
    let mut mode = OverlayMode::Region;
    let mut settings = Settings::default();
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--real" => real = true,
            "--window" => mode = OverlayMode::Window,
            "--no-dim" => settings.dim = false,
            "--no-crosshair" => settings.crosshair = false,
            other => {
                eprintln!("Unbekannter Schalter: {other}");
                return ExitCode::FAILURE;
            }
        }
    }

    // Eigener Thread, damit die Notbremse auch bei blockiertem Haupt-Thread greift.
    std::thread::spawn(|| {
        std::thread::sleep(TIME_LIMIT);
        eprintln!("Abbruch nach {} Sekunden", TIME_LIMIT.as_secs());
        exit(2);
    });

    gpui_platform::application().run(move |cx: &mut App| {
        cx.spawn(async move |cx| {
            if let Err(message) = run(real, mode, settings, cx).await {
                eprintln!("{message}");
                exit(1);
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
    ExitCode::SUCCESS
}

async fn run(
    real: bool,
    mode: OverlayMode,
    settings: Settings,
    cx: &mut AsyncApp,
) -> Result<(), String> {
    let generated = (!real).then(|| cx.update(|cx| generated(cx)));
    let trigger = Instant::now();
    let frozen = match generated {
        Some(frozen) => frozen,
        None => {
            let settings = settings.clone();
            cx.background_executor()
                .spawn(async move { capture(&settings) })
                .await?
        }
    };
    println!("Standbild fertig: {} ms", trigger.elapsed().as_millis());

    let task = cx.update(|cx| run_overlay(frozen, mode, &settings, cx));
    cx.spawn(async move |cx| report_first_frame(trigger, cx).await)
        .detach();
    let (_, selection) = task.await;
    println!("Auswahl: {selection:?}");
    println!(
        "Noch offene Fenster: {}",
        cx.update(|cx| cx.windows().len())
    );
    Ok(())
}

async fn report_first_frame(trigger: Instant, cx: &AsyncApp) {
    loop {
        if let Some(window) = cx.update(|cx| cx.windows().first().copied()) {
            let scheduled = cx.update(|cx| {
                window.update(cx, |_, window, _| {
                    // GPUI ruft den ersten Rückruf vor der Ausgabe des ersten Bildes
                    // auf, den zweiten danach. Der Wert liegt also bis zu ein Bild zu hoch.
                    window.on_next_frame(move |window, _| {
                        window.on_next_frame(move |_, _| {
                            println!("Erstes Bild: {} ms", trigger.elapsed().as_millis());
                        });
                    });
                })
            });
            if let Err(err) = scheduled {
                eprintln!("Zeit bis zum ersten Bild nicht messbar: {err:#}");
            }
            return;
        }
        cx.background_executor()
            .timer(Duration::from_millis(1))
            .await;
    }
}

/// Echtes Standbild. Die Ablage liegt in einem temporären Ordner und bleibt leer.
fn capture(settings: &Settings) -> Result<Frozen, String> {
    let folder = tempfile::tempdir().map_err(|e| e.to_string())?;
    let store = Store::open(folder.path().to_path_buf()).map_err(|e| e.to_string())?;
    CaptureFlow::new(Arc::new(MacBackend::new()), store)
        .begin(settings)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Es läuft schon eine Aufnahme".into())
}

/// Erzeugte Bilder für alle Monitore, nebeneinander angeordnet, mit erfundenen Fenstern.
fn generated(cx: &App) -> Frozen {
    let mut left = 0.;
    let mut displays = Vec::new();
    let mut windows = Vec::new();
    for display in cx.displays() {
        let size = display.bounds().size;
        let frame = RectF {
            x: left,
            y: 0.,
            w: f64::from(size.width.as_f32()),
            h: f64::from(size.height.as_f32()),
        };
        left += frame.w;
        let scale = 2.0;
        displays.push(FrozenDisplay {
            info: DisplayInfo {
                id: u64::from(display.id()) as u32,
                frame,
                scale,
            },
            image: Arc::new(pattern(
                (frame.w * f64::from(scale)) as u32,
                (frame.h * f64::from(scale)) as u32,
            )),
        });
        // Vorderstes zuerst: klein über groß, das zweite ragt über den rechten Rand.
        for (x, y, w, h) in [(0.2, 0.2, 0.3, 0.3), (0.4, 0.3, 0.7, 0.5)] {
            windows.push(WindowInfo {
                id: windows.len() as u32 + 1,
                frame: RectF {
                    x: frame.x + x * frame.w,
                    y: y * frame.h,
                    w: w * frame.w,
                    h: h * frame.h,
                },
                app_name: "Erfunden".into(),
                title: None,
            });
        }
    }
    Frozen { displays, windows }
}

/// Farbverlauf mit Linien alle 100 Pixel, damit ein Versatz sofort auffällt.
fn pattern(width: u32, height: u32) -> RgbaImage {
    RgbaImage::from_fn(width, height, |x, y| {
        if x % 100 < 2 || y % 100 < 2 {
            Rgba([255, 255, 255, 255])
        } else {
            Rgba([(x * 255 / width) as u8, (y * 255 / height) as u8, 160, 255])
        }
    })
}
