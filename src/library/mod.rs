//! Screenshot-Bibliothek auf der Platte: ein Ordner pro Eintrag mit
//! `original.png` und `meta.json`.

mod entry;
mod store;

pub use entry::{CaptureMode, Entry, LoadResult, Meta, NewEntry};
pub use store::{Store, StoreError};
