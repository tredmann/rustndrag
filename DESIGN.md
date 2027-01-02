---
name: Rustndrag
description: A neutral light table for screenshots, in a native Mac window
colors:
  background-dark: "#1e1e1e"
  background-light: "#ffffff"
  foreground-dark: "#fafafa"
  foreground-light: "#0a0a0a"
  muted-dark: "#2c2c2c"
  muted-light: "#f5f5f5"
  muted-foreground-dark: "#a8a8a8"
  muted-foreground-light: "#737373"
  border-dark: "#363636"
  border-light: "#e5e5e5"
  input-dark: "#454545"
  input-light: "#e5e5e5"
  switch-dark: "#545454"
  switch-light: "#d4d4d4"
  primary-dark: "#fafafa"
  primary-light: "#171717"
  selected-dark: "#1f6fe5"
  selected-light: "#0a5fd8"
  on-selected: "#ffffff"
  bar-dark: "#454545"
  bar-light: "#f5f5f5"
  bar-border-dark: "#6b6b6b"
  bar-border-light: "#d4d4d4"
  bar-field-dark: "#2c2c2c"
  bar-field-light: "#ffffff"
  bar-count-dark: "#c8c8c8"
  bar-count-light: "#666666"
  accent-blue-dark: "#60a5fa"
  accent-blue-light: "#2563eb"
  danger-dark: "#f87171"
  danger-light: "#ef4444"
  warning-dark: "#facc15"
  warning-light: "#eab308"
  annotation-red: "#e5261f"
  annotation-orange: "#f28c1a"
  annotation-yellow: "#f7d11e"
  annotation-green: "#2fa84f"
  annotation-blue: "#1f6fe5"
  annotation-violet: "#8a3ffc"
  annotation-black: "#000000"
  annotation-white: "#ffffff"
typography:
  title:
    fontFamily: ".SystemUIFont"
    fontSize: "14px"
    fontWeight: 600
    lineHeight: 1.618
  body:
    fontFamily: ".SystemUIFont"
    fontSize: "14px"
    fontWeight: 400
    lineHeight: 1.618
  hint:
    fontFamily: ".SystemUIFont"
    fontSize: "16px"
    fontWeight: 400
    lineHeight: 1.618
  label:
    fontFamily: ".SystemUIFont"
    fontSize: "12px"
    fontWeight: 400
    lineHeight: 1.618
rounded:
  label: "4px"
  radius: "6px"
  full: "9999px"
spacing:
  "1": "4px"
  "2": "8px"
  "3": "12px"
  "4": "16px"
components:
  button-outline:
    rounded: "{rounded.radius}"
    height: "32px"
    padding: "0 10px"
  button-small:
    rounded: "{rounded.radius}"
    height: "24px"
    padding: "0 8px"
  tile-dark:
    backgroundColor: "{colors.muted-dark}"
    rounded: "{rounded.radius}"
    padding: "4px"
  tile-light:
    backgroundColor: "{colors.muted-light}"
    rounded: "{rounded.radius}"
    padding: "4px"
  tile-label-selected-dark:
    backgroundColor: "{colors.selected-dark}"
    textColor: "{colors.on-selected}"
    typography: "{typography.body}"
    rounded: "{rounded.label}"
    padding: "0 4px"
  tile-label-selected-light:
    backgroundColor: "{colors.selected-light}"
    textColor: "{colors.on-selected}"
    typography: "{typography.body}"
    rounded: "{rounded.label}"
    padding: "0 4px"
  selection-bar-dark:
    backgroundColor: "{colors.bar-dark}"
    rounded: "{rounded.full}"
    height: "44px"
  selection-bar-light:
    backgroundColor: "{colors.bar-light}"
    rounded: "{rounded.full}"
    height: "44px"
  small-bar:
    rounded: "{rounded.full}"
    height: "36px"
    padding: "0 14px"
  icon-button:
    rounded: "{rounded.full}"
    size: "32px"
  drag-label-dark:
    backgroundColor: "{colors.selected-dark}"
    textColor: "{colors.on-selected}"
    typography: "{typography.body}"
    rounded: "{rounded.radius}"
    padding: "4px 8px"
  drag-label-light:
    backgroundColor: "{colors.selected-light}"
    textColor: "{colors.on-selected}"
    typography: "{typography.body}"
    rounded: "{rounded.radius}"
    padding: "4px 8px"
---

# Design System: Rustndrag

This file describes the look as built and the rules behind it. The code is the source of truth for values, and `design/rustndrag.figcraft` holds the editable views and components. Colour names follow the code (`theme.*` of `gpui-component`, and `src/ui/theme.rs`, which changes some dark colours and adds those for selection and bars); `-dark` and `-light` are the two modes. `px` in this file means points on the Mac.

## Overview

**Creative North Star: "The Light Table"**

Rustndrag is a neutral surface on which pictures lie. Screenshots bring every colour with them, so the interface brings almost none: dark grey or white ground, grey text, a grey tile only behind a selected picture. What is bright or coloured is either a picture or something the user must notice.

The controls sit at the edges and step back. The library has no separate title bar and no footer: the traffic lights, the capture buttons and the search share one row, pictures scroll visibly beneath it, and the bar at the bottom left appears only when something is selected or searched.

It stays a Mac window. Dragging, double-clicking the title row, full screen, native menus and the system font behave as everywhere else on macOS. The interface avoids coloured controls, the look of a web app and overloaded toolbars.

**Key Characteristics:**

- Neutral greys in dark and light, following the system appearance
- Blue only for selection and for frames and handles in the editor
- One compact text size for nearly everything
- Controls at the edge, pictures up to the window border
- Floating bars that appear only when they are needed

## Colors

An almost colourless palette: neutral greys carry the interface, and colour always means something.

### Primary

- **Ink** (`primary`, #fafafa dark, #171717 light): the chosen button of a group, switches that are on, the zoom slider. It is the strongest neutral, not a brand colour. A chosen button in an outlined group shows it as a translucent fill, not as solid ink.

### Secondary

- **Selection Blue** (`theme::selected`, #1f6fe5 dark, #0a5fd8 light): the frame around a selected picture, the fill behind its name, and the label that follows the pointer while dragging. Text on it is white.
- **Handle Blue** (`accent-blue`, `theme.blue`, #60a5fa dark, #2563eb light): frames, handles, caret and text selection in the editor. Never part of the saved image.

### Tertiary

- **Danger** (`danger`, #f87171 dark, #ef4444 light): error text in the settings, and at 12 % opacity the ground of error strips.
- **Warning** (`warning`, #facc15 dark, #eab308 light): at 12 % opacity the ground of the strip for broken entries.
- **Annotation colours**: red, orange, yellow, green, blue, violet, black and white. They belong to the user's picture, are the same in both modes, and appear in the interface only as swatches.

### Neutral

- **Table** (`background`): the ground of every window, the fade at the top of the library, and the opaque backing of the controls in its top row.
- **Tile** (`muted`): the ground behind a selected picture or one that cannot be shown, and the working area of the editor.
- **Quiet Text** (`muted-foreground`): file sizes, counts, hints, empty states.
- **Line** (`border`, `input`): separators, outlines of buttons and fields, the outline of pictures in the library (`input`) and of tiles that cannot show one (`border`).
- **Bar** (`theme::bar`, #454545 dark, #f5f5f5 light): the floating bars, in dark mode clearly lighter than a tile.
- **Bar Line** (#6b6b6b dark, #d4d4d4 light): the outline and dividers of the floating bars, and the hover of their icon buttons.
- **Switch** (`switch`): the track of a switch that is off.

### Named Rules

**The Pictures Own the Colour Rule.** A new control is neutral. Colour is allowed for selection, for editor handles, for errors and warnings, and for the annotation swatches. The cherry red of the app icon (#F32A52 to #B50B2C) stays in the icon.

**The Theme First Rule.** Colours come from `cx.theme()`, or from `src/ui/theme.rs` for selection and bars, so both modes work. The annotation colours and the black and white of the capture overlay are the fixed exceptions.

**The Bar Is Not a Tile Rule.** In dark mode a bar never has the colour of a tile, because it lies over tiles. Line and shadow alone do not separate them.

### Known Gaps

In light mode Danger as small text (`#ef4444` on white) reaches only about 3.8:1, calculated from the values above. Do not copy it into new places.

## Typography

**Font:** the macOS system font (`.SystemUIFont`, SF Pro) for everything. There is no display font and no monospaced font in the interface.

One size does nearly all the work. Hierarchy comes from weight, from the quiet grey and from position, not from scale.

### Hierarchy

- **Title** (600, 14): the title of the settings window and its section headings.
- **Body** (400, 14): buttons, fields, picture names, bars, messages, setting labels.
- **Label** (400, 12): file sizes, explanations under settings, error lines, details of broken entries, the size readout during a capture.
- **Hint** (400, 16): only the centred text in place of missing content, such as the empty library or an editor that is still loading.

Line height is GPUI's default of about 1.618. Names and status texts stay on one line and are truncated at the end.

Text the user writes onto a picture is separate: 12, 16, 20, 28, 40 or 64 points, drawn by `platform::draw`.

## Layout

Spacing follows steps of 4, 8, 12 and 16.

- **Title row:** 52 high in the library and the editor, 44 in the settings. Traffic lights start at 20 from the left, content at 97, or at 12 in full screen. The right margin is 12.
- **Library grid:** 16 padding and at least 16 between tiles. Tiles are 100 to 400 wide, 180 at first, with a height of 0.7 times the width. As many columns as fit; the remaining space goes between them.
- **Room for the bars:** the first row starts at 68 from the top, and the list ends with 68 of free space, so every picture can be scrolled clear of the controls.
- **Floating bars:** 16 from the window edge, selection or hits on the left, zoom on the right.
- **Editor:** tools in the title row, one property row of 24 below it, then the picture. The property row keeps its height so that the picture never jumps.
- **Settings:** sections with 16 padding and 12 between rows, separated by a line. Label and explanation on the left, control on the right.

Smallest windows: library 620 × 360, editor 640 × 420, settings 480 × 320. Below 760 the selection bar shortens its name field and its text; the editor shows the picture's name from 900.

German labels are often longer than English ones. A layout is finished only when both fit.

## Elevation & Depth

Depth comes from tone: in dark mode tiles are one step lighter than the table and bars clearly lighter than tiles; in light mode tiles are one step darker than the table. Only what floats above the pictures casts a shadow.

### Shadow Vocabulary

- **Floating bar** (`0 6px 20px rgba(0, 0, 0, 0.4)`): selection bar, hits and zoom, and pictures in flight or at the pointer. The same in both modes.

### The Fade

The top 68 of the library fade evenly from the table colour to transparent, so scrolled pictures shine through beside the buttons. This is how content passes under the title row, not decoration. The buttons and the search have an opaque backing so that no picture shows through them.

### Named Rules

**The Floating Means Shadow Rule.** Only elements that lie over pictures get a shadow. Tiles, sections and strips stay flat.

## Motion

Only what happens to a picture moves: copying, dragging out and deleting. Motion says what happened, it never decorates the rest of the window. Paths, times and curves are in `src/ui/motion.rs`.

- **Copy, library (520 ms):** a sheet of the thumbnail lifts 8 to the upper right and flies, shrinking, into the copy icon. The icon turns into a check mark for about a second.
- **Copy, editor (560 ms):** a sheet with a longer side of 180 appears over the middle of the picture and flies into the copy button. The button keeps its width while it shows the check mark.
- **Lift (260 ms):** a dragged picture leaves its tile, or grows out of the grip, and shrinks to a longer side of 110 beside the pointer, above the blue label. Several pictures form a stack of at most three. The originals stay in the grid at 35 % opacity.
- **Home (220 ms):** released inside the window, the pictures return to their place or to the grip. Outside the window macOS shows its own icon.
- **Fall apart (450 ms):** a deleted picture breaks into small squares that drift apart, sink a little, shrink to half and fade. Its tile fades in 120 ms. Several pictures start up to 160 ms apart, and the more there are, the coarser the pieces.
- **Close the gap (220 ms, after 60 ms):** the remaining tiles glide to their new places, also across rows. If the grid jumps so far that less than a row of them was in view before, they take their places at once. Only deleting does this; search, zoom and new captures change the grid at once.

### Named Rules

**The Nothing Waits Rule.** An animation takes no clicks and delays nothing. Copying again starts over.

**The Only What Happened Rule.** The copy flight starts after the picture is on the clipboard, and a picture falls apart only after the Trash has taken it. A failure shows its message and no motion.

**The Reduced Motion Rule.** With “Reduce motion” on in macOS, nothing flies or shrinks. A check mark fades in and out on the picture and in the icon, in the editor only in the button; a dragged picture is at the pointer at once; a deleted tile fades with its picture and the others take their places at once. The app reads the setting when it starts.

## Shapes

- **Controls and tiles** have gently rounded corners (6). The name under a tile has 4.
- **Floating bars** are full pills, and what sits inside them is round too: the name field and the 32-point icon buttons.
- **Colour swatches** are circles.
- **Handles** on the picture are white squares of 8 with a line of 1 in Handle Blue. Crop frame, object frame and the capture selection have square corners, because they mark exact pixels.
- **Lines** are 1 wide; the frame of a tile is 2. The line around a picture has square corners, like the picture.
- **Icons** are line drawings on a 16 × 16 grid with a 1.3 stroke, round ends and round joins, in the text colour (`src/ui/icons.rs`).

## Components

### Buttons

Quiet and outlined.

- **Shape:** 32 high with 10 padding, small ones 24 high with 8 padding, corners of 6.
- **Default:** outline. Related choices are joined into one group, such as Region, Window, Screen.
- **Chosen:** in a group where exactly one applies, the chosen button is both selected and primary. Selected alone is hardly visible in dark mode. Its edge runs all the way round: on the left it covers the grey divider, and nothing moves (`src/ui/choice.rs`).
- **Disabled:** half opacity, in place. Buttons do not disappear.
- **Focus:** a grey ring, only after keyboard input.
- **Ghost:** for small side actions such as hiding a message or clearing a shortcut.

### Icon Buttons

Round, 32, only in the selection bar. Hover fills them with Bar Line, pressing with the same colour at 70 %. Each has a tooltip, with the shortcut where there is one, and an accessibility label.

### Inputs

Search is 240 wide with a magnifier. The name field in the selection bar is a pill, 180 wide or 130 in narrow windows. Setting shortcuts uses an outlined button of 180 that shows it is listening while selected.

### Tiles

The picture is the component. It lies directly on the table with a line of 1 in `input` just outside it, so that dark pictures stay apart from the dark table and white ones from the white. It is always fully visible, never cropped to fill its tile. The tile keeps its size without being drawn, so selecting moves nothing, and all of it takes clicks. Name below at 14, file size at 12 in quiet grey, both centred. Selected: the grey tile with a frame of 2 in Selection Blue instead of the line, and the name white on the same blue. A click beside the tiles or Esc deselects. A picture that cannot be shown keeps a grey tile with a frame of 2 in `border`, with a short text and the cause as tooltip.

### Floating Bars

The signature component. A pill in its own colour with a line and a shadow: 44 high for the selection, 36 for hits and zoom. With one picture selected it shows name, count, edit and copy; with several, the count and copy; during a search without a selection, the hits. Otherwise the left side is empty. Clicks stop at the bar, scrolling passes through.

### Message Strips

Full width with a tinted ground, body text and a button to dismiss. They stay until dismissed or resolved. In the library and the settings they push the content down; in the editor they lie over the picture so that it does not move under the pointer.

### Editor Tools

One joined group: Select and Crop as words, rectangle, arrow and text as signs (▭, →, T) with tooltip and accessibility label. Below it, colour, then line width or text size, whichever fits the object. The handle ⠿ drags the image out; it is at half opacity while the file is not ready.

### Capture Overlay

Always black and white, whatever the mode, because it lies on any picture. The surroundings are dimmed with 35 % black. The selection has a white line inside a dark one, and the crosshair is a white line with a dark one beside it, so both show on every ground. The size in pixels stands beside the pointer, white on 75 % black, and moves to the other side at the screen edge. The crop frame in the editor dims what it cuts off with 50 % black.

## Do's and Don'ts

### Do:

- **Do** keep controls neutral and leave colour to the pictures.
- **Do** mark selection in the library with `theme::selected` and white text.
- **Do** show a control only when it applies, or keep it in place at half opacity if its disappearance would move other things.
- **Do** wrap every control in the title row in `title_row::control`, so that dragging it does not move the window.
- **Do** give every control without a word a tooltip and an accessibility label.
- **Do** check each change in dark and light, in German and English, and at the smallest window size.
- **Do** change components and variables in `design/rustndrag.figcraft` first, then the code, then this file if a rule or value changed.

### Don't:

- **Don't** bring a brand colour into the interface, not even the cherry red of the icon.
- **Don't** make it look like a web app: no cards, hero areas, promotional banners or decorative gradients.
- **Don't** build walls of icons. A rarely used function appears where it applies, not in a permanent bar.
- **Don't** add a second font or larger headings for emphasis.
- **Don't** cover a picture's own name, edge or colour without a way to scroll it clear.
- **Don't** put shadows on anything that does not float over pictures.
