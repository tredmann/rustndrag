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
| `RUSTNDRAG_KEYCHAIN` | path of another keychain, for testing | login keychain, or the search list for `bundle.sh` |

If the identity is missing or its name is ambiguous, `bundle.sh` stops. It never falls back to another one.

To make sure Rustndrag is never signed with certain certificates, list them in `scripts/identity.local`, one name per line. They are compared with the name and the subject of the certificate. Git ignores this file.

The certificate is only valid on your own Mac. For other Macs, use `release.sh`.

## Releasing for other Macs

`release.sh` signs the app with a Developer ID, has Apple notarize it and writes `dist/Rustndrag-<version>.zip`. This uploads the app to Apple. You need a paid Apple Developer membership and, once:

1. a “Developer ID Application” certificate with its private key in your login keychain,
2. an app-specific password for your Apple Account, stored as a profile in your keychain: `xcrun notarytool store-credentials <profile>`.

```sh
RUSTNDRAG_SIGN_IDENTITY="Developer ID Application: <name> (<team id>)" \
RUSTNDRAG_NOTARY_PROFILE=<profile> \
scripts/release.sh
```

Both variables are required. If Apple rejects the app, the script shows Apple's log and writes no zip.

The app contains `THIRD-PARTY-LICENSES`, the licenses of everything built into it. After every change to `Cargo.lock`, run `scripts/licenses.sh` (needs `cargo install cargo-about --locked --features cli`) and check the differences. Packages without a license text of their own are covered by hand in `licenses/additional.txt`.

Afterwards `dist/Rustndrag.app` carries the Developer ID. Run `bundle.sh` again before you go on developing, because macOS ties the screen recording permission to the signature.

## Controls in the title row

The windows have no separate title bar; free space in the top row moves the window. Wrap every control you put there in `title_row::control` (`src/ui/title_row.rs`). Without it, pressing the control moves the window and a double click zooms it.

## Adding a language

Using French as an example:

1. Copy `locales/en.yml` to `locales/fr.yml` and translate the texts. Leave placeholders such as `%{name}` as they are.
2. Create `resources/fr.lproj/InfoPlist.strings` with the reason for recording the screen.
3. Add `fr` to `CFBundleLocalizations` in `resources/Info.plist` and to `src/ui/language.rs`, including its plural rule.

`cargo test` reports missing texts, differing placeholders and forgotten entries.

## Icon

`scripts/icon.sh` creates `resources/icon.icns` from `scripts/icon.swift`.
