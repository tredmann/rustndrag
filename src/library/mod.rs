//! Screenshot-Bibliothek auf der Platte: ein Ordner pro Eintrag mit
//! `original.png` und `meta.json`, bei bearbeiteten dazu `edits.json` und `edited.png`.

mod edits;
mod entry;
mod query;
mod store;

pub use edits::{Output, OutputError, Stamp, Ticket};
pub use entry::{
    BrokenReason, CaptureMode, EDITED_FILE, EDITS_FILE, Entry, LoadResult, META_VERSION, Meta,
    NewEntry,
};
pub use query::{SearchText, filter_sorted, filter_sorted_with, next_name};
pub use store::{Store, StoreError};
