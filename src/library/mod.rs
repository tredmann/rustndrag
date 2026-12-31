//! Screenshot-Bibliothek auf der Platte: ein Ordner pro Eintrag mit
//! `original.png` und `meta.json`.

mod entry;
mod query;
mod store;

pub use entry::{BrokenReason, CaptureMode, Entry, LoadResult, Meta, NewEntry};
pub use query::{SearchText, filter_sorted, filter_sorted_with, next_name};
pub use store::{Store, StoreError};
