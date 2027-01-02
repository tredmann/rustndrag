# Rustndrag

A native screenshot app for macOS, written in Rust with [GPUI](https://crates.io/crates/gpui).

![The Rustndrag library window with one picture selected, some of the pictures cropped or annotated](docs/images/library.png)

Capture a region, a single window or the whole screen. Every capture goes straight into a library, where you can search, rename, copy and delete it, or drag it into another app as a PNG file.

- **Quick preview:** The space bar shows the selected image large, and the arrow keys move on to the next one.
- **Editor:** Double-click a capture to crop it or to add rectangles, arrows and text. In the settings you can have the editor open after every single capture.
- **Keyboard shortcuts:** Each kind of capture can have a system-wide shortcut. None is set at first.
- **Private:** No telemetry. The app only goes online to look for updates on GitHub once a day, sends nothing about you or your images, and you can turn that off.
- **Languages:** English and German. At launch, Rustndrag follows the language of your Mac, or the one you chose for it in System Settings. If neither is available, it uses English.

macOS doesn’t always report that another app already uses a shortcut. If the message “Already taken by another app” doesn’t appear, the shortcut may still be in use elsewhere.

Rustndrag is inspired by SnapNDrag but is an independent project, not affiliated with its maker. It contains none of its code, graphics or sounds.

## Installation

You need a Mac with Apple Silicon and macOS 14 or later.

1. Download the zip file from the [latest release](https://github.com/tredmann/rustndrag/releases/latest) and open it.
2. Move `Rustndrag.app` to your Applications folder and start it.

The app is signed and notarized by Apple.

## Updates

Once a day, Rustndrag asks GitHub whether there is a new version and offers to install it. You can also choose “Check for Updates…” in the Rustndrag menu. In the settings you can turn the daily check off, or have new versions installed automatically when you quit. Before the app restarts for an update, it saves your edits.

As with any download, GitHub sees your IP address and the name and version of the app. Version 1.0.0 doesn’t have this feature yet, so replace it by hand once. Updates are handled by [Sparkle](https://sparkle-project.org).

To build it yourself, see [DEVELOPMENT.md](DEVELOPMENT.md).

## Allowing screen recording

If Rustndrag isn’t allowed to record the screen yet, it says so when you start a capture and opens the right place in System Settings with one click. You may need to restart the app afterwards.

## Editor

Everything you add can still be changed after you close the editor, and the original is never overwritten. Each step is saved automatically. “Original” removes all edits, and ⌘Z brings them back as long as the window is open.

| Key | Effect |
|---|---|
| V, C, R, A, T | Select, Crop, Rectangle, Arrow, Text |
| ⇧ while dragging | square, or 45° steps for arrows |
| Return | apply the crop, or start a new line in text |
| Esc | cancel, finish text or deselect; never closes the window |
| Arrow keys, with ⇧ | move the selected object by 1 or 10 pixels |
| Delete | remove the selected object |
| ⌘Z, ⇧⌘Z | undo, redo |
| ⌘C | copy the edited image, or the selected text while typing |
| ⌘+, ⌘−, ⌘0 | zoom in, zoom out, fit |
| ⌘W | close the window |

Double-click a text to change it. Use the ⠿ handle to drag the image into another app.

Copying and dragging always pass on the edited image, from the editor and from the library. If the latest change can’t be saved, nothing is passed on and a message tells you why.

## Where your files are

| What | Where |
|---|---|
| Captures | `~/Pictures/Rustndrag Library/`, one folder per capture with `original.png` and `meta.json`, plus `edits.json` and `edited.png` once edited |
| Settings | `~/Library/Application Support/Rustndrag/settings.json` |
| Update settings | `~/Library/Preferences/app.rustndrag.Rustndrag.plist` |
| Cache (thumbnails, files for dragging) | `~/Library/Caches/app.rustndrag.Rustndrag/` |

You can delete the cache at any time while the app isn’t running.

## Restoring a deleted capture

Deleted captures are in the macOS Trash, each as a folder. The folder isn’t named after the capture but after the time it was taken plus four random characters, for example `20261231-080100-096-ed6a`. The image inside is `original.png`.

1. Drag the whole folder from the Trash directly into `~/Pictures/Rustndrag Library/`, not into a subfolder, and don’t rename it. The Finder doesn’t always offer “Put Back” here.
2. Quit Rustndrag with ⌘Q and open it again. Closing the window isn’t enough, because the library is only read at launch.

The name and the time of the capture come back too, because they are stored in `meta.json` in the same folder.

## License

[MIT](LICENSE). The licenses of the open-source packages built into the app are in [THIRD-PARTY-LICENSES](THIRD-PARTY-LICENSES).
