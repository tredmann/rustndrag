//! Oberfläche: App-Zustand, die Fenster und Texte.

mod app;
mod choice;
mod debris;
mod editor;
mod flights;
mod grid;
mod handout;
mod icons;
mod jobs;
pub mod language;
mod library_window;
mod model;
mod motion;
mod preview;
mod settings_window;
pub mod strings;
mod theme;
mod thumb_cache;
mod title_row;
mod updates;

pub use app::{AppState, Paths, launch};
pub use editor::EditorWindow;
pub use jobs::{Job, Jobs};
pub use library_window::LibraryWindow;
pub use model::{Direction, Gone, LibraryEvent, LibraryModel};
pub use preview::Viewer;
pub use updates::{UpdateGate, Updater};
