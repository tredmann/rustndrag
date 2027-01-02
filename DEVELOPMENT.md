# Developing Rustndrag

How to build, test and sign the app, and how to add a language. What the app does is described in the [README](README.md).

Code comments, script output and the design documents in `docs/superpowers/` are in German.

## Requirements

- A Mac with Apple Silicon and macOS 14 or later
- [rustup](https://rustup.rs): `rust-toolchain.toml` names the right Rust version, which is downloaded with the first build.
- Xcode, because one dependency compiles Swift code

If you also have Rust from Homebrew, `~/.cargo/bin` must come first in your `PATH`. `bundle.sh` takes care of that itself.

## Building

Create the development certificate once:

```sh
scripts/dev-cert.sh
```

Then, for every build:

```sh
scripts/bundle.sh
open dist/Rustndrag.app
```

`bundle.sh` builds, signs and verifies the app. It replaces an existing `dist/Rustndrag.app` only after everything has succeeded.

Start the app with `open` or from the Finder. If you run the binary inside the bundle directly from a terminal, the terminal’s screen recording permission applies instead of Rustndrag’s.

## Testing

```sh
cargo test
```

The tests don’t open real windows, capture the screen, or touch the Trash or the clipboard.

To try the app without touching your own library, point `RUSTNDRAG_LIBRARY` at another folder. The settings (`.settings.json`) and the cache (`.cache/`) are then stored there as well:

```sh
open --env RUSTNDRAG_LIBRARY="$HOME/rustndrag-test" dist/Rustndrag.app
```

To start it in a particular language, add `--args -AppleLanguages '(en)'`.

## Signing

macOS ties the screen recording permission to the signature. Every build is therefore signed with the same certificate, otherwise you would have to grant the permission again after each build.

`dev-cert.sh` creates the self-signed certificate “Rustndrag Dev”, valid for ten years, and puts it into your login keychain. `codesign` is the only program that gets access to the key. If the certificate already exists, nothing happens. If macOS asks for your login password at the first signing, choose “Always Allow”. If you delete the certificate and create it again, you have to allow screen recording once more.

| Variable | Meaning | Default |
|---|---|---|
| `RUSTNDRAG_SIGN_IDENTITY` | exact name of the identity | `Rustndrag Dev` |
| `RUSTNDRAG_CODESIGN_FLAGS` | more options for `codesign` (`bundle.sh` only) | empty |
| `RUSTNDRAG_UPDATES` | `1` adds Sparkle and the update address (`bundle.sh` only). `release.sh` sets it; a development build would otherwise replace itself with the release. It also selects the Cargo profile `dist`, see [Releasing](#releasing-for-other-macs). | empty |
| `RUSTNDRAG_KEYCHAIN` | path of another keychain, for testing | login keychain, or the search list for `bundle.sh` |

If the identity is missing or its name is ambiguous, `bundle.sh` stops. It never falls back to another one.

To make sure Rustndrag is never signed with certain certificates, list them in `scripts/identity.local`, one name per line. They are compared with the name and the subject of the certificate. Git ignores this file.

The certificate is only valid on your own Mac. For other Macs, use `release.sh`.

## Releasing for other Macs

`release.sh` signs the app with a Developer ID, has Apple notarize it and writes `dist/Rustndrag-<version>.zip` and `dist/appcast.xml`. This uploads the app to Apple. You need a paid Apple Developer membership and, once:

1. a “Developer ID Application” certificate with its private key in your login keychain,
2. an app-specific password for your Apple Account, stored as a profile in your keychain: `xcrun notarytool store-credentials <profile>`,
3. the key that signs updates, see [Updates](#updates).

```sh
RUSTNDRAG_SIGN_IDENTITY="Developer ID Application: <name> (<team id>)" \
RUSTNDRAG_NOTARY_PROFILE=<profile> \
RUSTNDRAG_NOTES=<notes.md> \
scripts/release.sh
```

Releases are built with the Cargo profile `dist`, which optimizes across all crates and removes the symbols. The app is little more than half the size of a development build, but a full build takes several minutes, and macOS crash reports show addresses instead of function names for Rustndrag’s own code.

All three variables are required. The notes are a Markdown file that the update window shows. If Apple rejects the app, the script shows Apple's log and writes no zip.

The app contains `THIRD-PARTY-LICENSES`, the licenses of everything built into it. After every change to `Cargo.lock` or to the version of Sparkle, run `scripts/licenses.sh` (needs `cargo install cargo-about --locked --features cli`) and check the differences. Packages without a license text of their own are covered by hand in `licenses/additional.txt`.

Afterwards `dist/Rustndrag.app` carries the Developer ID. Run `bundle.sh` again before you go on developing, because macOS ties the screen recording permission to the signature.

### Updates

[Sparkle](https://sparkle-project.org) finds and installs updates. `scripts/sparkle.sh` downloads a fixed version, checks its checksum and keeps it in `target/sparkle/`. Only releases contain it; the app loads it at launch, so `cargo build` and `cargo test` don’t need it. The update settings of a release are in `resources/updates.plist`.

Installed apps read `appcast.xml` from the latest GitHub release. No other server is involved. Drafts are invisible to them, so a version is offered from the moment it is published.

Updates are signed with a key of their own, stored in the login keychain under the account `rustndrag`. Its public part is `SUPublicEDKey` in `resources/updates.plist`. Whoever has the private part can sign an update that every installed app accepts.

- Create it once with `"$(scripts/sparkle.sh)/bin/generate_keys" --account rustndrag`.
- Keep a backup outside the repository: the same command with `-x <file>` exports the key, `-f <file>` imports it on another Mac.
- Never change the key and the Developer ID certificate in the same version. Installed apps accept a new key only from an app that is still signed with the old certificate.

`scripts/check-appcast.sh` checks an appcast and its zip the way an installed app would. `release.sh` runs it.

To try updates on your Mac without uploading anything, run `scripts/update-trial.sh <empty folder>` with `RUSTNDRAG_SIGN_IDENTITY` set to a Developer ID. It builds two versions of a trial app with its own identifier, library and key, and prints how to go on. Afterwards run `bundle.sh` again.

### README picture

`docs/images/library.png` shows the library in dark mode and in English, scrolled a little so that the pictures shine through the fade at the top, with one picture selected, on a background in the colours of the app icon. All pictures in it are made up; never use real screenshots. You need a Retina display and Python 3.10 or newer with Pillow.

```sh
scripts/bundle.sh
scripts/readme-picture/picture.py library /path/to/new-folder
open -n --env RUSTNDRAG_LIBRARY=/path/to/new-folder dist/Rustndrag.app --args -AppleLanguages '(en)'
```

Keep the window at its initial size. Scroll until the top row is about half hidden, select a picture in the middle, then photograph the window without its shadow: run `screencapture -o -w window.png` and click the window. The traffic lights must be coloured, so the window has to be in front. Then put it on the background:

```sh
scripts/readme-picture/picture.py compose window.png
```

### Checklist for a new version

Uploading to Apple, pushing and publishing each need the maintainer's consent. `X.Y.Z` stands for the new version.

1. Set the version in `Cargo.toml` and twice in `resources/Info.plist` (`CFBundleShortVersionString` and `CFBundleVersion`), then run `cargo update -p rustndrag --offline` to carry it into `Cargo.lock`. `bundle.sh` stops if `Cargo.toml` and `Info.plist` differ.
2. If dependencies or Sparkle changed since the last release, run `scripts/licenses.sh` and check the differences.
3. Run `cargo test` and `cargo clippy --all-targets`. If the library looks different from the last release, renew the [README picture](#readme-picture).
4. Commit everything and merge it into `main`. Build from exactly this commit, with a clean working tree.
5. Write the release notes and run `scripts/release.sh` as shown above. It must report `source=Notarized Developer ID` and end with the paths of the zip and the appcast.
6. Push `main`, then create the release as a draft, which only maintainers can see:

   ```sh
   (cd dist && shasum -a 256 Rustndrag-X.Y.Z.zip > Rustndrag-X.Y.Z.zip.sha256)
   gh release create vX.Y.Z --draft --target "$(git rev-parse HEAD)" \
       --title "Rustndrag X.Y.Z" --notes-file <notes.md> \
       dist/Rustndrag-X.Y.Z.zip dist/Rustndrag-X.Y.Z.zip.sha256 dist/appcast.xml
   ```

7. Download the zip from the draft on another Mac, so that macOS checks it like any download. Start the app, capture a region, a window and the screen, edit an image and drag it into another app.
8. Publish with `gh release edit vX.Y.Z --draft=false --latest`. Only now does GitHub create the tag `vX.Y.Z`, on the commit given in step 6.
9. Check the result: `git fetch --tags`, `git rev-parse 'vX.Y.Z^{commit}'` must give the commit you built, and the zip downloaded from the release page must match its checksum. Then check what installed apps see:

   ```sh
   curl -sL -o /tmp/appcast.xml https://github.com/tredmann/rustndrag/releases/latest/download/appcast.xml
   scripts/check-appcast.sh /tmp/appcast.xml dist/Rustndrag-X.Y.Z.zip X.Y.Z
   ```
10. Update an older version that is installed on another Mac with “Check for Updates…”.

If a problem turns up before step 8, delete the draft, fix it and start again at step 4. Never replace the zip of a published release; publish a new version instead. Never mark a release without `appcast.xml` as the latest one, otherwise the check fails for everybody.

The README links to the latest release and needs no change.

## Controls in the title row

The windows have no separate title bar; free space in the top row moves the window. Wrap every control you put there in `title_row::control` (`src/ui/title_row.rs`). Without it, pressing the control moves the window and a double click zooms it.

## Adding a language

Using French as an example:

1. Copy `locales/en.yml` to `locales/fr.yml` and translate the texts. Leave placeholders such as `%{name}` as they are.
2. Create `resources/fr.lproj/InfoPlist.strings` with the reason for recording the screen.
3. Add `fr` to `CFBundleLocalizations` in `resources/Info.plist` and to `src/ui/language.rs`, including its plural rule.
4. If Sparkle has the language too, keep its `.lproj` folder in `scripts/bundle.sh`, which removes all others.

`cargo test` reports missing texts, differing placeholders and forgotten entries.

## Icon

`scripts/icon.sh` creates `resources/icon.icns` from the PNGs in `resources/icon/`. They are finished files with margin and shadow; the symbol is slightly larger at 16 and 32 pixels. `icon-macos-1024.svg` in the same folder is the vector source without the shadow. After a change, replace the PNGs, run the script and update the component “App-Icon” in `design/rustndrag.figcraft`.
