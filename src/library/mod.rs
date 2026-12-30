//! Screenshot-Bibliothek auf der Platte: ein Ordner pro Eintrag mit
//! `original.png` und `meta.json`.

mod entry;
mod query;
mod store;

pub use entry::{CaptureMode, Entry, LoadResult, Meta, NewEntry};
pub use query::{filter_sorted, next_name};
pub use store::{Store, StoreError};
