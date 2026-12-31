//! Handprobe für das Auswahl-Overlay. Legt sich über alle Monitore, endet mit
//! der Auswahl, mit Esc oder Rechtsklick, und spätestens nach 20 Sekunden.
//! Speichert nichts. Ohne `--real` entsteht auch keine Aufnahme.
//!
//! Mit `--window` erscheint das Fenster unter dem Mauszeiger nach kurzer Ruhe
//! vollständig vorn. Ohne `--real` verdeckt das rote das blaue zum Teil.
//!
//!     PATH=$HOME/.cargo/bin:$PATH cargo run --release --example overlay_smoke -- [Schalter]
//!
//!     --real          echtes Standbild statt erzeugter Bilder
//!     --window        Fenster statt Bereich wählen
//!     --no-dim        nicht abdunkeln
//!     --no-crosshair  kein Fadenkreuz
//!     --seconds <n>   von selbst enden und vorher die Lage der Fenster ausgeben

use std::process::{ExitCode, exit};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::FutureExt as _;
use futures::future::{Either, select};
use gpui::{App, AsyncApp};
use image::{Rgba, RgbaImage, imageops};
use rustndrag::capture::macos::MacBackend;
use rustndrag::capture::{
    CaptureError, CaptureFlow, DisplayInfo, Frozen, FrozenDisplay, WindowInfo,
};
use rustndrag::geometry::RectF;
use rustndrag::library::Store;
use rustndrag::overlay::{
    OverlayMode, PreviewLoader, preview_loader, run_overlay, window_placement,
};
use rustndrag::settings::Settings;

const TIME_LIMIT: Duration = Duration::from_secs(20);
/// Pixel pro Punkt der erzeugten Bilder.
const SCALE: f32 = 2.0;
/// So lange braucht ein erzeugtes Fensterbild, ungefähr wie eine echte Aufnahme.
const PREVIEW_TIME: Duration = Duration::from_millis(100);

fn main() -> ExitCode {
    let mut real = false;
    let mut mode = OverlayMode::Region;
    let mut settings = Settings::default();
    let mut seconds = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--real" => real = true,
            "--window" => mode = OverlayMode::Window,
            "--no-dim" => settings.dim = false,
            "--no-crosshair" => settings.crosshair = false,
            "--seconds" => {
                let Some(value) = args.next().and_then(|n| n.parse::<u64>().ok()) else {
                    eprintln!("--seconds braucht eine ganze Zahl");
                    return ExitCode::FAILURE;
                };
                seconds = Some(Duration::from_secs(value));
            }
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
            if let Err(message) = run(real, mode, settings, seconds, cx).await {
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
    seconds: Option<Duration>,
    cx: &mut AsyncApp,
) -> Result<(), String> {
    let generated = (!real).then(|| cx.update(|cx| generated(cx)));
    let previews = match &generated {
        Some(frozen) => generated_previews(&frozen.windows),
        None => preview_loader(Arc::new(MacBackend::new())),
    };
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

    let task = cx.update(|cx| run_overlay(frozen, mode, &settings, previews, cx));
    cx.spawn(async move |cx| report_first_frame(trigger, cx).await)
        .detach();
    // Ohne `--seconds` erst nach der Notbremse, also nie.
    let end = cx
        .background_executor()
        .timer(seconds.unwrap_or(2 * TIME_LIMIT));
    match select(task, end).await {
        Either::Left(((_, selection), _)) => println!("Auswahl: {selection:?}"),
        Either::Right(((), task)) => {
            cx.update(report_placement);
            // Verworfen schließt das Overlay seine Fenster selbst, kurz darauf.
            drop(task);
            cx.background_executor()
                .timer(Duration::from_millis(100))
                .await;
        }
    }
    println!(
        "Noch offene Fenster: {}",
        cx.update(|cx| cx.windows().len())
    );
    Ok(())
}

fn report_placement(cx: &mut App) {
    for window in cx.windows() {
        match window.update(cx, |_, window, _| window_placement(window)) {
            Ok(Ok(placement)) => println!(
                "Fenster {:?}\nMonitor {:?}\nTastatur: {}, Tasten erreichen GPUI: {}",
                placement.window, placement.screen, placement.key, placement.keys_reach_gpui
            ),
            Ok(Err(err)) => eprintln!("Lage unbekannt: {err}"),
            Err(err) => eprintln!("Fenster nicht erreichbar: {err:#}"),
        }
    }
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
        displays.push(FrozenDisplay {
            info: DisplayInfo {
                id: u64::from(display.id()) as u32,
                frame,
                scale: SCALE,
            },
            image: Arc::new(pattern(pixels(frame.w), pixels(frame.h), 160)),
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
    // Hinterstes zuerst, damit das vordere verdeckt wie auf einem echten Bildschirm.
    for display in &mut displays {
        let image = Arc::make_mut(&mut display.image);
        for window in windows.iter().rev() {
            let x = (window.frame.x - display.info.frame.x) * f64::from(SCALE);
            let y = (window.frame.y - display.info.frame.y) * f64::from(SCALE);
            imageops::replace(image, &window_picture(window), x as i64, y as i64);
        }
    }
    Frozen { displays, windows }
}

fn generated_previews(windows: &[WindowInfo]) -> PreviewLoader {
    let windows = windows.to_vec();
    Arc::new(move |id| {
        let window = windows.iter().find(|w| w.id == id).cloned();
        async move {
            std::thread::sleep(PREVIEW_TIME);
            window
                .map(|window| window_picture(&window))
                .ok_or(CaptureError::WindowGone)
        }
        .boxed()
    })
}

/// Rot für die vorderen, blau für die hinteren Fenster, mit Linien.
fn window_picture(window: &WindowInfo) -> RgbaImage {
    let mut image = pattern(pixels(window.frame.w), pixels(window.frame.h), 60);
    let main = if window.id % 2 == 1 { 0 } else { 2 };
    for pixel in image.pixels_mut() {
        pixel.0[main] = 230;
    }
    image
}

fn pixels(points: f64) -> u32 {
    (points * f64::from(SCALE)) as u32
}

/// Farbverlauf mit Linien alle 100 Pixel, damit ein Versatz sofort auffällt.
fn pattern(width: u32, height: u32, blue: u8) -> RgbaImage {
    RgbaImage::from_fn(width, height, |x, y| {
        if x % 100 < 2 || y % 100 < 2 {
            Rgba([255, 255, 255, 255])
        } else {
            Rgba([(x * 255 / width) as u8, (y * 255 / height) as u8, blue, 255])
        }
    })
}
