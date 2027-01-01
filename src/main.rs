use std::process::ExitCode;
use std::sync::Arc;

use rustndrag::capture::macos::MacBackend;
use rustndrag::ui::language::{from_system, set_language};
use rustndrag::ui::{self, AppState, Paths};

fn main() -> ExitCode {
    // Vor allem anderen, auch der erste Fehler soll die richtige Sprache haben.
    set_language(from_system());
    let paths = match Paths::from_env() {
        Ok(paths) => paths,
        Err(err) => {
            eprintln!("{err}");
            return ExitCode::FAILURE;
        }
    };
    let app = gpui_platform::application();
    app.on_reopen(|cx| {
        // Vor dem Ende des Starts gibt es noch nichts zu zeigen.
        if cx.has_global::<AppState>() {
            AppState::show_library(cx);
        }
    });
    app.run(|cx| ui::launch(paths, Arc::new(MacBackend::new()), cx));
    ExitCode::SUCCESS
}
