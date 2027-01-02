# Rustndrag

Native macOS screenshot app in Rust with GPUI, inspired by SnapNDrag Pro 4.5.6 but not affiliated with its maker: capture a region, window or screen, keep everything in a library, edit, and pass the image on by copy or drag.

The user speaks German. Talk to them in German; code identifiers, commit messages and this file are English, code comments are German. UI texts exist in German and English. `README.md` (for users) and `DEVELOPMENT.md` (for developers) are English only (`2027-01-01-englische-readme-design.md`).

## Every change starts with a brainstorming

Before any change, run the skill `superpowers:brainstorming` and write a spec from it. Build only after the user has approved the spec.

This covers new features, changed behaviour, bug fixes and refactorings, even if they look small. The only exceptions are trivial changes that do not affect behaviour, such as typos or formatting. When in doubt, a change is not trivial.

For a bug, the cause may be investigated first. The fix itself needs a spec; for small bugs a few sentences are enough.

## Design changes start in FigCraft

`design/rustndrag.figcraft` holds the current UI as editable layers: views, components and colour variables named as in the code (`2027-01-01-figcraft-design.md`).

- Discuss changes to the look there first, then write the spec, then the code. Afterwards bring the file in line with what was built.
- Change components and variables, not single copies in the views.
- Drive it with `/Applications/FigCraft.app/Contents/MacOS/figcraft-cli mcp`, with `design/` as automation read and write root; use `--headless`. The open window refuses this folder until it is set as agent folder in FigCraft (Preferences › AI agents). Save or close the file there before editing it headless, and reload it afterwards. Port 7100 is not needed.
- The file is public like the rest of the repository: placeholder images only, no real screenshots.
- `DESIGN.md` describes the look and its rules, `PRODUCT.md` users, purpose and principles (both English). Read them before design work, and update `DESIGN.md` when a rule or value changes.

## Specs are committed

The specs in `docs/superpowers/specs/` together are the complete list of all features and decisions.

- Each spec is stored there as `YYYY-MM-DD-<topic>-design.md` (in German) and committed with the implementation at the latest, never left out.
- It names the feature, every decision with its reason, and what is deliberately not done. Markers: [N] said or chosen by the user, [V] proposal the user did not object to, [E] decision by the author.
- Decisions made during implementation are added to the spec before the work is finished.
- If a spec replaces an earlier decision, the old passage gets a pointer to the new spec. Old specs are never deleted.

## Status (2027-01-02, latest release 1.4.1)

| Part | State | Spec |
|---|---|---|
| Stage 0: overlay and drag spike | done, findings in `docs/superpowers/notes/etappe-0.md` | main design |
| Stage 1: capture, hotkeys, library, search, drag, copy, app bundle | done | `2026-12-30-rustndrag-design.md` (main design) |
| Quick preview with the space bar (Quick Look) | done | `2026-12-31-schnellvorschau-design.md` |
| Stage 2a: editor with crop, rectangle, arrow, text, undo, copy and drag | done | `2026-12-31-editor-design.md` |
| German and English UI, chosen from the language of the Mac | done | `2027-01-01-mehrsprachigkeit-design.md` |
| Integrated title bar and floating bars in the library | done | `2027-01-01-integrierte-titelleiste-design.md` |
| Distribution with the user's own Developer ID and notarisation, releases on GitHub | done, follow “Checklist for a new version” in `DEVELOPMENT.md` | main design |
| Automatic updates with Sparkle from the GitHub releases, from 1.1.0 | done, first real update to 1.1.2 worked | `2027-01-02-automatische-updates-design.md` |
| Smaller releases with the Cargo profile `dist` | done, released with 1.1.1 | `2027-01-02-kleinere-app-design.md` |
| New app icon | done, released with 1.1.1 | `2027-01-02-app-icon-design.md` |
| App icon and README picture in cherry red | done, released with 1.3.1 | `2027-01-02-icon-kirsche-design.md` |
| Lighter dark mode, floating bars with their own colours | done, released with 1.1.2 | `2027-01-02-hellerer-hintergrund-design.md` |
| README picture on a coloured background, made with `scripts/readme-picture/` | done | `2027-01-02-readme-bild-design.md` |
| Animation for copying and dragging out, in the library and the editor | done, released with 1.2.0 | `2027-01-02-animation-kopieren-ziehen-design.md` |
| Animation for deleting in the library | done, released with 1.3.0 | `2027-01-02-animation-loeschen-design.md` |
| Deselecting in the library, tiles without a frame unless selected | done, released with 1.4.0 | `2027-01-02-auswahl-und-kacheln-design.md` |
| Chosen buttons in a group have their edge on the left too | done, released with 1.4.1 | `2027-01-02-kante-aktiver-knopf-design.md` |
| Stage 2b: oval, highlighter, blur, emoji tool, PNG/JPEG export | on hold, the user is happy with the current features | none yet |
| Stage 3: folders, own trash, list view, batch rename, timer, last selection, scaling, sharing, printing, menu bar icon, floating window, login item | not started | main design |

Do not start or push parts that are on hold. The main design describes the full vision, so a feature mentioned there is not necessarily built; this table and the code decide. The plans in `docs/superpowers/plans/` are historical.

The repository is public at `github.com/tredmann/rustndrag` under the MIT licence (`2027-01-01-veroeffentlichung-design.md`). Everything pushed is public: no company names, private paths or secrets in files or commit messages. The user's everyday copy is `/Applications/Rustndrag.app`; from 1.1.0 on it updates itself from the published releases, development builds never do.

## Commands

A Homebrew Rust may come first in the `PATH`, so put rustup in front. The toolchain is pinned in `rust-toolchain.toml`.

```sh
export PATH=$HOME/.cargo/bin:$PATH
cargo test                    # everything; no real windows, captures, Trash or clipboard
cargo test --lib editor       # one area
cargo +stable fmt
cargo clippy --all-targets    # three known hints: capture/macos.rs (2), geometry.rs (1); add none
scripts/bundle.sh             # builds, signs and verifies dist/Rustndrag.app
scripts/licenses.sh           # after every change to Cargo.lock or Sparkle's version: renews THIRD-PARTY-LICENSES
scripts/release.sh            # Developer ID, notarisation, zip, appcast; profile `dist`, takes minutes; uploads to Apple, ask first
scripts/check-appcast.sh      # checks appcast and zip the way an installed app would
scripts/update-trial.sh <dir> # two local trial versions to test updates; opens nothing, uploads nothing
```

Try the app with a separate library, never with the user's real one:

```sh
open --env RUSTNDRAG_LIBRARY=/path/to/test-folder dist/Rustndrag.app
```

Library, settings and cache then all live in that folder. Start the app with `open`, not by running the binary: otherwise the terminal's screen recording permission applies. `examples/fill_library.rs` creates test entries. The `*_smoke.rs` examples open real windows or capture the real screen, so announce them first.

## Architecture

| Path | Responsibility |
|---|---|
| `src/capture/` | `CaptureBackend` trait, ScreenCaptureKit backend (`macos.rs`), capture flow without GPUI or macOS (`flow.rs`) |
| `src/overlay/` | selection on a frozen image, one window per display; `selection.rs` is the pure state |
| `src/library/` | on-disk store, entries, search; `edits.rs` saves edits and renders the output |
| `src/edit/` | editor document, geometry, text model, undo history; free of GPUI and macOS |
| `src/platform.rs`, `src/platform/` | narrow native calls; `draw.rs` draws annotations, `quick_look.rs` wraps the preview panel, `sparkle.rs` loads Sparkle at launch |
| `src/output.rs`, `src/thumbs.rs`, `src/cache_dir.rs` | drag files, clipboard, thumbnails, cache cleanup |
| `src/hotkeys.rs`, `src/settings.rs` | global hotkeys, settings file |
| `src/ui/app.rs`, `src/ui/app/` | `AppState`: paths, windows, preferences, the only way to start a capture, quitting |
| `src/ui/model.rs`, `src/ui/model/` | `LibraryModel`: entries, selection, saving edits; independent of windows |
| `src/ui/grid.rs`, `library_window.rs`, `thumb_cache.rs`, `preview.rs` | library window |
| `src/ui/title_row.rs`, `src/ui/icons.rs` | top row that replaces the title bar in all windows (wrap its controls in `control`), line icons |
| `src/ui/library_window/bars.rs` | title row, fade, selection bar, hits and zoom of the library |
| `src/ui/editor/` | editor window: `canvas` (view and layers), `tools`, `typing`, `cropping`, `passing` (copy and drag), `toolbar` |
| `src/ui/theme.rs` | the colours that differ from `gpui-component`: dark mode, selection, floating bars; call its `init` instead of `gpui_component::init` |
| `src/ui/choice.rs` | button groups where exactly one applies; use `one_of` instead of `ButtonGroup` for them |
| `src/ui/updates.rs`, `src/ui/app/updates.rs` | `Updater` trait, when it runs, keeping captures and update windows apart |
| `src/ui/handout.rs` | copy and drag, shared by library and editor |
| `src/ui/motion.rs` | paths, times and sizes of all animations, without windows |
| `src/ui/flights.rs`, `src/ui/debris.rs`, `src/ui/grid/glide.rs` | flying pictures and the check mark for copy and drag; deleted pictures falling apart; the remaining tiles closing the gap |
| `src/ui/jobs.rs` | accepted work that must finish before the app quits |
| `locales/*.yml` | all visible texts, one file per language |
| `src/ui/strings.rs` | the only access to these texts; which message belongs to which error |
| `src/ui/language.rs` | supported languages, plural rules, the language in use |

On disk: `~/Pictures/Rustndrag Library/<entry>/` holds `original.png`, `meta.json` and, once edited, `edits.json` and `edited.png`. Settings are in `~/Library/Application Support/Rustndrag/`, Sparkle's in `~/Library/Preferences/app.rustndrag.Rustndrag.plist`, the cache in `~/Library/Caches/app.rustndrag.Rustndrag/`.

## Rules that must hold

**Data**

- `original.png` is never written after the capture. (The user accepted that the Preview app can change it when opened through Quick Look.)
- Files are written to a temporary file first and then renamed.
- Broken entries are shown, never deleted. An unreadable `edits.json`, or one from a newer version, is never overwritten; a broken settings file is backed up first.
- `meta.json` and `edits.json` carry a version. Raise it only if an older app would misread the file; an added field does not count and survives rewriting in `meta.json`. Entries from a newer version are shown as broken and left alone.
- `edits.json` is the truth; `edited.png` can always be regenerated. Stamps tie it to the original and the result.
- Errors are never swallowed: they reach the user in the language of the app, and a message must not get lost because a window closes or the app quits.

**Passing images on**

- Every output goes through `Store::output`: copy, drag, thumbnails and preview use the edited image.
- If the latest state cannot be saved, copy and drag hand out nothing and say why. They never fall back to an older state or the uncropped original.
- Copy and drag first take over an open crop frame or open text, from the editor and from the library.

**Code**

- One drawing path: `platform::draw` draws for the window and for the file, so both look the same.
- Native code only in `src/capture/`, `src/platform.rs` and `src/platform/`, each `unsafe` with a SAFETY comment.
- User-facing text only in `locales/*.yml`, used only through `src/ui/strings.rs`. Sparkle's own windows are the one exception. Every language is complete; tests compare the files. Adding one is described in `DEVELOPMENT.md`.
- `rust-i18n` stays at the version `gpui-component` uses, otherwise each has its own language setting.
- Unit tests run in German, `with_language` switches one test. Tests in `tests/` call `set_language` themselves.
- No network access except for updates (only Sparkle, only GitHub, can be turned off), no telemetry. No graphics, sounds or files from SnapNDrag.
- Minimum macOS 14, Apple Silicon only. `gpui` and `gpui-component` are pinned to exact versions and are updated together.
- Never block the UI thread. The one exception is the wait of at most 2 seconds for drag files.

**GPUI pitfalls**

- A window must not close itself inside its own event handler; use `cx.defer` or a task.
- `RenderImage` expects BGRA with straight alpha. Release replaced or closed images with `drop_image`.
- The test executor is single-threaded. Real Quick Look, drags, input methods and hotkeys are replaced in tests and need a check by hand.

## Signing and the user's Mac

- Sign only with the self-signed certificate "Rustndrag Dev", releases with the user's own Developer ID. Never use the company certificates in the keychain, and never let a script choose an identity on its own. Blocked names are listed in the git-ignored `scripts/identity.local`; keep that file.
- Do not delete or recreate "Rustndrag Dev": macOS ties the screen recording permission to it.
- Updates are signed with the Sparkle key `rustndrag` in the login keychain. Never read, export or replace its private part; the public part is in `resources/updates.plist`.
- Ask before changing the keychain, before uploading anything to Apple and before pushing anywhere.
- Work on a branch; merge into `main` only when the user says so.
- Tests and experiments never touch `~/Pictures`, `~/Library`, the real Trash or the real clipboard. Announce windows, captures and permission dialogs before triggering them.

## Known gaps

- Not checked in the real app: settings and editor in English, the per-app language in System Settings, the translated permission prompt, several displays, time until the overlay appears, revoked permission, restoring an entry from the Trash.
- Updates: an update while an edit cannot be saved. (A real update to 1.1.2 worked and kept the screen recording permission.) No capture starts during a manual search or while a modal Sparkle alert is open, and such an alert ends a running selection; not seen in the real app.
- No log file; technical causes only go to stderr. Crash reports of releases built with `dist` show addresses instead of function names.
- Two running instances on the same library are not protected against each other.
- Changing the display arrangement during a selection is not noticed.
- An open editor does not reload the original if another app changes it. A hand-edited `edits.json` is only noticed at the next save.
- The message about a dropped crop can be lost when quitting at the wrong moment.
- Word jumps in Thai text can get stuck in the editor.
