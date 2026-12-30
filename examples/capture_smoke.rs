//! Handprobe für das Aufnahme-Backend: schreibt jeden Monitor und das vorderste
//! Fenster nach `target/smoke/`. Fotografiert den echten Bildschirm.
//!
//!     PATH=$HOME/.cargo/bin:$PATH cargo run --example capture_smoke

use std::fs;
use std::path::Path;
use std::process::ExitCode;

use rustndrag::capture::CaptureBackend;
use rustndrag::capture::macos::MacBackend;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let backend = MacBackend::new();
    // Nur prüfen, den Systemdialog nicht auslösen.
    if !backend.has_permission() {
        return Err(
            "Berechtigung „Bildschirmaufnahme“ fehlt. Bitte in Systemeinstellungen > \
             Datenschutz & Sicherheit für das Terminal erteilen, das Terminal neu starten \
             und noch einmal versuchen."
                .into(),
        );
    }
    let out = Path::new("target/smoke");
    fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;

    let under_cursor = backend.display_under_cursor().map_err(|e| e.to_string())?;
    println!("Monitor unter dem Mauszeiger: {under_cursor}");
    for display in backend.displays().map_err(|e| e.to_string())? {
        let image = backend
            .capture_display(display.id, true)
            .map_err(|e| format!("Monitor {}: {e}", display.id))?;
        let path = out.join(format!("display_{}.png", display.id));
        image
            .save(&path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        println!(
            "Monitor {}: Rahmen {:?}, Skala {}, Bild {}×{} -> {}",
            display.id,
            display.frame,
            display.scale,
            image.width(),
            image.height(),
            path.display()
        );
    }

    let windows = backend.windows().map_err(|e| e.to_string())?;
    println!("{} Fenster, vorderstes zuerst:", windows.len());
    for window in windows.iter().take(5) {
        println!(
            "  {} {} {:?} {:?}",
            window.id, window.app_name, window.title, window.frame
        );
    }
    let Some(front) = windows.first() else {
        return Err("Kein Fenster zum Aufnehmen gefunden.".into());
    };
    println!(
        "Vorderstes Fenster ({}): {}×{} Punkte",
        front.app_name, front.frame.w, front.frame.h
    );
    // Zweimal, damit man sieht, ob die Ausgabegröße Platz für den Schatten lässt
    // oder das Fenster verkleinert.
    for (shadow, file) in [(false, "window.png"), (true, "window_shadow.png")] {
        let image = backend
            .capture_window(front.id, false, shadow)
            .map_err(|e| format!("Fenster {} (Schatten {shadow}): {e}", front.id))?;
        let path = out.join(file);
        image
            .save(&path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        println!(
            "  Schatten {}: Bild {}×{} Pixel -> {}",
            if shadow { "an" } else { "aus" },
            image.width(),
            image.height(),
            path.display()
        );
    }
    Ok(())
}
