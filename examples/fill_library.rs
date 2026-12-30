//! Füllt einen Ordner mit erzeugten Testeinträgen und misst danach das Laden und
//! Suchen. Liegen schon genug Einträge darin, wird nur gemessen.
//!
//!     cargo run --release --example fill_library <ordner> 5000
//!     RUSTNDRAG_LIBRARY=<ordner> cargo run --release

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use chrono::{Duration, Local};
use image::{Rgba, RgbaImage};
use rustndrag::library::{CaptureMode, Meta, NewEntry, Store, StoreError, filter_sorted};

const THREADS: usize = 8;
const APPS: [&str; 5] = ["Google Chrome", "Vorschau", "Mail", "Xcode", "Finder"];
const TITLES: [&str; 5] = [
    "Übersicht der Rechnungen, Dezember",
    "Karte von Hawaii, Straßen und Häfen",
    "Hotelbuchung bestätigt",
    "main.rs, rustndrag",
    "Entwürfe",
];
const QUERIES: [&str; 6] = [
    "",
    "r",
    "rechn",
    "chrome übersicht",
    "screenshot_49",
    "gibtsnicht",
];

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let dir = args.next().map(PathBuf::from);
    let count = args.next().and_then(|n| n.to_str()?.parse::<usize>().ok());
    let (Some(dir), Some(count)) = (dir, count) else {
        eprintln!("Aufruf: fill_library <ordner> <anzahl>");
        return ExitCode::FAILURE;
    };
    match run(dir, count) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}

fn run(dir: PathBuf, count: usize) -> Result<(), StoreError> {
    let store = Store::open(dir)?;
    let next = AtomicUsize::new(store.load()?.entries.len());
    std::thread::scope(|scope| {
        let fill = || -> Result<(), StoreError> {
            loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                if index >= count {
                    return Ok(());
                }
                store.add(entry(index))?;
            }
        };
        let workers: Vec<_> = (0..THREADS).map(|_| scope.spawn(fill)).collect();
        workers
            .into_iter()
            .try_for_each(|worker| worker.join().expect("ein Thread ist abgestürzt"))
    })?;

    let started = Instant::now();
    let entries = store.load()?.entries;
    println!(
        "{} Einträge geladen in {:.0?}",
        entries.len(),
        started.elapsed()
    );
    for query in QUERIES {
        let mut times: Vec<_> = (0..50)
            .map(|_| {
                let started = Instant::now();
                std::hint::black_box(filter_sorted(&entries, query));
                started.elapsed()
            })
            .collect();
        times.sort();
        let hits = filter_sorted(&entries, query).len();
        println!(
            "Suche {query:?}: {hits} Treffer, Median {:.2?}, längste {:.2?}",
            times[times.len() / 2],
            times[times.len() - 1]
        );
    }
    Ok(())
}

/// Ein Bild in Bildschirmgröße mit wechselnder Farbe, Form und Beschriftung.
fn entry(index: usize) -> NewEntry {
    let (width, height) = [(1440, 900), (900, 1200), (1600, 500), (640, 640)][index % 4];
    let seed = index as u32;
    let base = [
        (seed * 53 % 200 + 40) as u8,
        (seed * 97 % 200 + 40) as u8,
        (seed * 31 % 200 + 40) as u8,
    ];
    let image = RgbaImage::from_fn(width, height, |x, y| {
        let shade = if (x / 40 + y / 40 + seed).is_multiple_of(5) {
            30
        } else {
            (y * 60 / height) as u8
        };
        Rgba([
            base[0].saturating_sub(shade),
            base[1].saturating_sub(shade),
            base[2].saturating_sub(shade),
            255,
        ])
    });
    NewEntry {
        image,
        meta: Meta {
            version: 1,
            name: format!("screenshot_{}", index + 1),
            captured_at: Local::now() - Duration::days(365) + Duration::minutes(index as i64),
            mode: CaptureMode::Window,
            app_name: Some(APPS[index % APPS.len()].to_string()),
            window_title: Some(TITLES[index / 3 % TITLES.len()].to_string()),
            width,
            height,
            scale: 2.0,
            extra: Default::default(),
        },
    }
}
