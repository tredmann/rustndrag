//! Code, Sprachdateien und App-Paket müssen dieselben Sprachen nennen.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

use rustndrag::ui::language::Language;

fn root(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

/// Die Namen ohne Endung aller Einträge mit dieser Endung.
fn stems(dir: &str, extension: &str) -> BTreeSet<String> {
    std::fs::read_dir(root(dir))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension() == Some(OsStr::new(extension)))
        .map(|path| path.file_stem().unwrap().to_str().unwrap().to_string())
        .collect()
}

fn plutil(args: &[&str], file: &Path) -> String {
    let output = Command::new("/usr/bin/plutil")
        .args(args)
        .arg(file)
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(output.status.success(), "{}: {text}", file.display());
    text
}

fn value(key: &str, format: &str, file: &Path) -> String {
    plutil(&["-extract", key, format, "-o", "-"], file)
        .trim()
        .to_string()
}

#[test]
fn bundle_and_code_name_the_same_languages() {
    let codes: BTreeSet<String> = Language::ALL.map(|l| l.code().to_string()).into();
    assert_eq!(stems("locales", "yml"), codes);
    assert_eq!(stems("resources", "lproj"), codes);

    let info = root("resources/Info.plist");
    let listed: BTreeSet<String> =
        serde_json::from_str(&value("CFBundleLocalizations", "json", &info)).unwrap();
    assert_eq!(listed, codes);
    assert_eq!(value("CFBundleDevelopmentRegion", "raw", &info), "en");

    for code in codes {
        let strings = root("resources")
            .join(format!("{code}.lproj"))
            .join("InfoPlist.strings");
        plutil(&["-lint"], &strings);
        assert!(!value("NSScreenCaptureUsageDescription", "raw", &strings).is_empty());
    }
}
