# Product

<!-- impeccable:product-schema 1 -->

## Platform

macos

Native macOS app, written in Rust with GPUI. Not a website, not a web view, not an iPhone or iPad app: browser tooling, CSS advice and touch conventions do not apply. Minimum macOS 14, Apple Silicon only.

## Users

- **Its author**, who takes and passes on screenshots every day and comes from SnapNDrag Pro. Their workflow decides scope and behaviour.
- **Anyone who often passes screenshots on**, for example in development, support or documentation. They don't know SnapNDrag and must get along without instructions.

If the two conflict, the author's workflow wins.

The job: get a region, a window or the screen into another app, cropped or annotated if needed, without a detour through the Finder, and find it again later.

## Product Purpose

Rustndrag captures, keeps, edits and passes on screenshots. It exists because SnapNDrag Pro could no longer be downloaded for another Mac.

It succeeds when the path from shortcut to finished image in another app takes no more steps than in SnapNDrag. It fails when a capture is lost, an original is overwritten, or selecting a region feels sluggish.

## Positioning

Every capture goes into a library without asking, and from there straight into the next app by copy or drag. All of it stays on the user's Mac: no account, no cloud, no telemetry, readable files in an ordinary folder, open source under MIT.

## Operating Context

- Used in passing, in the middle of other work, often started by a system-wide shortcut while another app is in front. No shortcut is set at first.
- Images leave by copy or by dragging a PNG file into other apps.
- Needs the macOS screen recording permission. The app explains what is missing and opens the right place in System Settings.
- Distributed as a signed and notarised app through GitHub releases, updated with Sparkle.

## Capabilities and Constraints

**Built**

- Capture of region, window and screen, with optional shortcuts.
- Library with grid, zoom, search, renaming, quick preview (space bar), copy, drag and delete to the macOS Trash.
- Editor with crop, rectangle, arrow, text, undo and redo. Edits stay changeable after closing.
- Settings and automatic updates that can be turned off.

**On hold or not started:** oval, highlighter, blur, emoji, JPEG export, folders, list view, timer, sharing, printing, menu bar icon and more. The status table in `CLAUDE.md` is authoritative. Do not design as if these existed.

**Must hold**

- The original is never overwritten by Rustndrag, and every edit can be taken back.
- Copy and drag always pass on the latest edited image. If it can't be saved, nothing is passed on and a message says why.
- Errors reach the user in the language of the app; broken entries are shown, never deleted.
- Network access only to look for and load updates from GitHub.
- The interface is complete in German and English, so layouts must fit both. Visible texts live in `locales/*.yml`.
- Light and dark appearance are both supported.
- Changes to the look are discussed in `design/rustndrag.figcraft` first, then specified, then built.

**Terminology:** Library, Region, Window, Screen, Original, Drag Out. In German: Library, Bereich, Fenster, Bildschirm, Original, Herausziehen; exact wording in `locales/`.

## Brand Commitments

- The name Rustndrag and the app icon in `resources/icon/`.
- Inspired by SnapNDrag but independent of its maker. Never use its code, graphics, sounds or files, and never imply a connection.

## Evidence on Hand

- Screenshot of the library: `docs/images/library.png`.
- Editable views and components with placeholder images: `design/rustndrag.figcraft`.
- Features and decisions with reasons: `docs/superpowers/specs/` (in German).
- There are no testimonials, user numbers, press or benchmarks. Do not invent any.
- The repository is public: no real screenshots, company names or private paths.

## Product Principles

1. **The shortest way into the next app wins.** Every extra step between capture and passing on needs a good reason.
2. **Nothing gets lost.** Keep the original, save continuously, and say so when something fails.
3. **Never pass on the wrong image silently.** Passing on nothing with a reason is better than an old state.
4. **It stays on the Mac.** No feature may require an account, a cloud or telemetry.
5. **Clear without instructions.** The author's workflow decides, but a first-time user must understand what they see.

## Accessibility & Inclusion

A solid baseline, no formal standard:

- readable contrast in light and dark,
- everything important reachable by keyboard,
- controls labelled for assistive technology.

This is the goal for future work. The current interface has not been audited against it.
