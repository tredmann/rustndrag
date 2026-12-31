use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use anyhow::Context;
use image::imageops::FilterType;
use image::{DynamicImage, RgbaImage};

use crate::cache_dir::{check_id, for_each_name, ignore_missing, own_dir};

const MAX_EDGE: u32 = 512;
const THUMBS_DIR: &str = "thumbs";

/// Warum es kein Vorschaubild gibt, mit der technischen Ursache.
#[derive(Debug, thiserror::Error)]
pub enum ThumbError {
    #[error("{0:#}")]
    Original(anyhow::Error),
    #[error("{0:#}")]
    Cache(anyhow::Error),
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Vorschaubild unter `<cache>/thumbs/<id>.png`, längste Kante höchstens 512
/// Pixel, Seitenverhältnis erhalten, nie vergrößert. Ein vorhandenes Bild wird
/// zurückgegeben, ohne `source` zu dekodieren, solange es dieselbe Änderungszeit
/// hat. `source` ist die Datei aus `Store::output`. Parallele Aufrufe sind
/// sicher, weil erst fertig geschrieben und dann umbenannt wird.
pub fn thumbnail(id: &str, source: &Path, cache: &Path) -> Result<PathBuf, ThumbError> {
    let dir = cache.join(THUMBS_DIR);
    let target = dir.join(format!("{id}.png"));
    // Vor dem Lesen: Ändert sich `source` dabei, passt die Zeit beim nächsten Mal nicht.
    let modified = modified_at(source)
        .with_context(|| format!("{} lesen", source.display()))
        .map_err(ThumbError::Original)?;
    // Lässt sich die Zeit nicht lesen, wird das Vorschaubild neu erzeugt.
    if target.is_file() && modified_at(&target).is_ok_and(|time| time == modified) {
        return Ok(target);
    }
    fs::create_dir_all(&dir)
        .with_context(|| format!("{} anlegen", dir.display()))
        .map_err(ThumbError::Cache)?;

    let image = open(source).map_err(ThumbError::Original)?;
    let (width, height) = fit(image.width(), image.height());
    let image = if (width, height) == (image.width(), image.height()) {
        image
    } else {
        image.resize_exact(width, height, FilterType::Lanczos3)
    };

    let tmp = dir.join(format!(
        ".{id}.{}.{}.tmp",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let written = image
        .save_with_format(&tmp, image::ImageFormat::Png)
        .with_context(|| format!("{} schreiben", tmp.display()))
        .and_then(|()| {
            File::open(&tmp)
                .and_then(|file| file.set_modified(modified))
                .with_context(|| format!("Zeit von {} setzen", tmp.display()))
        })
        .and_then(|()| {
            fs::rename(&tmp, &target).with_context(|| format!("{} umbenennen", tmp.display()))
        });
    if let Err(err) = written {
        // Der ursprüngliche Fehler bleibt der, der zurückgegeben wird.
        if let Err(cleanup) = fs::remove_file(&tmp)
            && cleanup.kind() != std::io::ErrorKind::NotFound
        {
            eprintln!("Temp-Datei {} nicht entfernt: {cleanup}", tmp.display());
        }
        return Err(ThumbError::Cache(err));
    }
    // Wurde der Eintrag inzwischen gelöscht, lief das Aufräumen vielleicht schon.
    if !source.exists() {
        ignore_missing(fs::remove_file(&target))
            .with_context(|| format!("{} entfernen", target.display()))
            .map_err(ThumbError::Cache)?;
        let gone = anyhow::anyhow!("{} gibt es nicht mehr", source.display());
        return Err(ThumbError::Original(gone));
    }
    Ok(target)
}

fn modified_at(path: &Path) -> io::Result<SystemTime> {
    fs::metadata(path)?.modified()
}

fn open(path: &Path) -> anyhow::Result<DynamicImage> {
    image::open(path).with_context(|| format!("{} lesen", path.display()))
}

/// Das Vorschaubild selbst. Lässt sich die Datei im Cache nicht lesen, wird sie
/// einmal gelöscht und neu erzeugt.
pub fn load_thumbnail(id: &str, source: &Path, cache: &Path) -> Result<RgbaImage, ThumbError> {
    let image = match open(&thumbnail(id, source, cache)?) {
        Ok(image) => image,
        Err(err) => {
            eprintln!("Vorschaubild wird neu erzeugt: {err:#}");
            remove_thumbnail(id, cache)
                .context("defektes Vorschaubild entfernen")
                .map_err(ThumbError::Cache)?;
            open(&thumbnail(id, source, cache)?).map_err(ThumbError::Cache)?
        }
    };
    Ok(image.into_rgba8())
}

/// Entfernt das Vorschaubild eines gelöschten Eintrags.
pub fn remove_thumbnail(id: &str, cache: &Path) -> io::Result<()> {
    check_id(id)?;
    match own_dir(cache, THUMBS_DIR)? {
        Some(dir) => ignore_missing(fs::remove_file(dir.join(format!("{id}.png")))),
        None => Ok(()),
    }
}

/// Entfernt Vorschaubilder und liegen gebliebene Temp-Dateien, deren Eintrag es
/// laut `exists` nicht mehr gibt. Alles andere im Ordner bleibt liegen.
pub fn sweep_thumbnails(cache: &Path, exists: impl Fn(&str) -> bool) -> io::Result<()> {
    let Some(dir) = own_dir(cache, THUMBS_DIR)? else {
        return Ok(());
    };
    for_each_name(&dir, |name| match entry_id(name) {
        Some(id) if !exists(id) => ignore_missing(fs::remove_file(dir.join(name))),
        _ => Ok(()),
    })
}

/// Die Id aus `<id>.png` oder `.<id>.<pid>.<nr>.tmp`.
fn entry_id(name: &str) -> Option<&str> {
    let id = match name.strip_prefix('.') {
        Some(tmp) => tmp.strip_suffix(".tmp")?.rsplitn(3, '.').nth(2)?,
        None => name.strip_suffix(".png")?,
    };
    (!id.is_empty()).then_some(id)
}

/// Zielmaße: längste Kante höchstens `MAX_EDGE`, keine Kante unter 1 Pixel.
fn fit(width: u32, height: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= MAX_EDGE {
        return (width, height);
    }
    let scale = |edge: u32| {
        let scaled =
            (u64::from(edge) * u64::from(MAX_EDGE) + u64::from(longest) / 2) / u64::from(longest);
        (scaled as u32).max(1)
    };
    (scale(width), scale(height))
}

#[cfg(test)]
mod tests {
    use super::entry_id;

    #[test]
    fn id_is_read_from_own_file_names_only() {
        assert_eq!(entry_id("a-1.png"), Some("a-1"));
        assert_eq!(entry_id("mit.punkt.png"), Some("mit.punkt"));
        assert_eq!(entry_id(".a-1.123.0.tmp"), Some("a-1"));
        assert_eq!(entry_id(".mit.punkt.123.0.tmp"), Some("mit.punkt"));
        for other in [".DS_Store", "notiz.txt", ".png", ".1.2.tmp"] {
            assert_eq!(entry_id(other), None, "{other}");
        }
    }
}
