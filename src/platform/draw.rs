//! Zeichnet Objekte mit CoreGraphics und CoreText. Einziger Zeichenweg, für das
//! Fenster (`layer`) wie für die Datei (`compose`). Von jedem Thread aus benutzbar.

use anyhow::bail;
use core_foundation::attributed_string::CFMutableAttributedString;
use core_foundation::base::{CFRange, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::string::CFString;
use core_graphics::base::{kCGBitmapByteOrder32Little, kCGImageAlphaPremultipliedFirst};
use core_graphics::color::CGColor;
use core_graphics::color_space::{CGColorSpace, kCGColorSpaceSRGB};
use core_graphics::context::CGContext;
use core_graphics::geometry::{CGAffineTransform, CGPoint};
use core_text::font::{CTFont, CTFontRef};
use core_text::line::CTLine;
use core_text::string_attributes::{
    kCTFontAttributeName, kCTForegroundColorFromContextAttributeName,
};
use image::RgbaImage;
use image::imageops::crop_imm;
use objc2::rc::{Retained, autoreleasepool};
use objc2_app_kit::{NSFont, NSFontWeightSemibold};

use crate::edit::{Color, Edits, Object, PixelRect, Point, Rect, Shape};

/// Größte Kantenlänge einer Textur auf Apple Silicon und damit auch von `layer`.
pub const MAX_TEXTURE: u32 = 16384;

/// Kasten einschließlich Linie, Pfeilspitze und Überhang der Schrift, in Bildpixeln.
pub fn bounds(object: &Object, factor: f64) -> Rect {
    match &object.shape {
        Shape::Rect { rect, line } => grown(*rect, line * factor / 2.),
        Shape::Arrow { from, to, line } => {
            let outline = arrow_outline(*from, *to, *line, factor);
            around(outline.iter().copied()).unwrap_or(Rect {
                x: from.x,
                y: from.y,
                w: 0.,
                h: 0.,
            })
        }
        Shape::Text { at, text, size } => {
            let layout = Layout::new(text, size * factor);
            let mut corners = vec![(0., 0.), layout.size()];
            let context = bitmap(1, 1);
            for (i, (_, line)) in layout.lines.iter().enumerate() {
                let ink = line.get_image_bounds(&context);
                if ink.size.width > 0. && ink.size.height > 0. {
                    // CoreText misst von der Grundlinie nach oben. Ein Pixel Rand
                    // deckt die Kantenglättung der Schrift.
                    let base = layout.baseline(i);
                    let (x, y) = (ink.origin.x, base - ink.origin.y);
                    corners.push((x - 1., y - ink.size.height - 1.));
                    corners.push((x + ink.size.width + 1., y + 1.));
                }
            }
            around(corners.into_iter().map(|(x, y)| Point {
                x: at.x + x,
                y: at.y + y,
            }))
            .expect("der Textkasten hat immer zwei Ecken")
        }
    }
}

/// Breite und Höhe des Textkastens in Bildpixeln; leere Zeilen zählen mit.
pub fn text_size(text: &str, points: f64, factor: f64) -> (f64, f64) {
    Layout::new(text, points * factor).size()
}

/// Einfügemarke vor Byte `index`: linke obere Ecke relativ zu `at`, und ihre Höhe.
pub fn caret(text: &str, points: f64, factor: f64, index: usize) -> (Point, f64) {
    let font = system_font(points * factor);
    let index = text.floor_char_boundary(index);
    let row = text[..index].matches('\n').count();
    // Nur diese Zeile, sonst dauerte eine Auswahl über viele Zeilen zu lange.
    let start = text[..index].rfind('\n').map_or(0, |at| at + 1);
    let content = text[start..].split('\n').next().unwrap_or_default();
    let units = text[start..index].encode_utf16().count();
    let height = line_height(&font);
    let at = Point {
        x: set_line(content, &font).get_string_offset_for_string_index(units as isize),
        y: row as f64 * height,
    };
    (at, height)
}

/// Byte-Index zur Stelle relativ zu `at`, immer an einer Zeichengrenze.
pub fn index_at(text: &str, points: f64, factor: f64, at: Point) -> usize {
    let layout = Layout::new(text, points * factor);
    // Der Zuschlag fängt Rundung ab: `caret` liefert genau die Oberkante der Zeile.
    let row = ((at.y / layout.line_height + 1e-6) as usize).min(layout.lines.len() - 1);
    let (start, line) = &layout.lines[row];
    let units = line.get_string_index_for_position(CGPoint::new(at.x, 0.));
    let content = text[*start..].split('\n').next().unwrap_or_default();
    let mut seen = 0;
    for (byte, c) in content.char_indices() {
        seen += c.len_utf16() as isize;
        if seen > units {
            return start + byte;
        }
    }
    start + content.len()
}

/// Objekte im Bereich `area` (Bildpixel) mit `zoom` Gerätepixeln je Bildpixel, BGRA
/// mit geradem Alpha. Angebrochene Pixel werden rechts und unten aufgerundet, das
/// Bild ist also `width / zoom` Bildpixel breit. `None` bei leerer Fläche und bei
/// mehr als `MAX_TEXTURE` Pixeln Kantenlänge.
pub fn layer(objects: &[Object], factor: f64, area: Rect, zoom: f64) -> Option<RgbaImage> {
    let side = |length: f64| {
        let pixels = length * zoom;
        // Der Abzug fängt Rechenreste ab, 10 · 1,1 ist etwas mehr als 11.
        (pixels > 0. && pixels <= f64::from(MAX_TEXTURE))
            .then(|| (pixels - 1e-6).ceil().max(1.) as u32)
    };
    let (width, height) = (side(area.w)?, side(area.h)?);
    let mut data = raster(objects, factor, (area.x, area.y), zoom, width, height);
    for p in data.as_chunks_mut::<4>().0 {
        let alpha = u32::from(p[3]);
        if alpha != 0 && alpha != 255 {
            for c in &mut p[..3] {
                *c = ((u32::from(*c) * 255 + alpha / 2) / alpha).min(255) as u8;
            }
        }
    }
    RgbaImage::from_raw(width, height, data)
}

/// Original samt Objekten, auf den Zuschnitt beschränkt, RGBA.
pub fn compose(original: &RgbaImage, edits: &Edits, factor: f64) -> anyhow::Result<RgbaImage> {
    let (width, height) = original.dimensions();
    let mut limited = Edits {
        crop: edits.crop,
        objects: Vec::new(),
    };
    if !limited.clamp_crop(width, height) {
        bail!("der Zuschnitt liegt außerhalb des Bildes");
    }
    let (crop, mut image) = match limited.crop {
        Some(c) => (c, crop_imm(original, c.x, c.y, c.w, c.h).to_image()),
        None => (
            PixelRect {
                x: 0,
                y: 0,
                w: width,
                h: height,
            },
            original.clone(),
        ),
    };
    // Gezeichnet wird nur, wo im Ausschnitt etwas liegt, in ganzen Pixeln.
    let (crop_x, crop_y) = (f64::from(crop.x), f64::from(crop.y));
    let (crop_w, crop_h) = (f64::from(crop.w), f64::from(crop.h));
    let (mut x0, mut y0, mut x1, mut y1) = (crop_w, crop_h, 0f64, 0f64);
    let mut visible = Vec::new();
    for object in &edits.objects {
        let b = bounds(object, factor);
        let left = (b.x - crop_x).floor().max(0.);
        let top = (b.y - crop_y).floor().max(0.);
        let right = (b.x + b.w - crop_x).ceil().min(crop_w);
        let bottom = (b.y + b.h - crop_y).ceil().min(crop_h);
        if left < right && top < bottom {
            (x0, y0) = (x0.min(left), y0.min(top));
            (x1, y1) = (x1.max(right), y1.max(bottom));
            visible.push(object);
        }
    }
    if visible.is_empty() {
        return Ok(image);
    }
    let (w, h) = ((x1 - x0) as u32, (y1 - y0) as u32);
    let drawn = raster(visible, factor, (crop_x + x0, crop_y + y0), 1., w, h);
    let (x0, y0) = (x0 as usize, y0 as usize);
    let (w, stride) = (w as usize * 4, crop.w as usize * 4);
    let rows = image.chunks_exact_mut(stride).skip(y0);
    for (target, source) in rows.zip(drawn.chunks_exact(w)) {
        let target = &mut target[x0 * 4..][..w];
        for (t, s) in target
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(source.as_chunks::<4>().0)
        {
            blend(t, s);
        }
    }
    Ok(image)
}

/// Legt ein BGRA-Pixel mit vormultipliziertem Alpha über eines in RGBA mit geradem.
fn blend(target: &mut [u8; 4], &[b, g, r, alpha]: &[u8; 4]) {
    if alpha == 0 {
        return;
    }
    // Wie viel vom Untergrund bleibt und wie deckend das Ergebnis ist, je mal 255².
    let rest = u32::from(target[3]) * (255 - u32::from(alpha));
    let total = u32::from(alpha) * 255 + rest;
    for (t, s) in target.iter_mut().zip([r, g, b]) {
        let sum = u32::from(s) * 255 * 255 + u32::from(*t) * rest;
        *t = ((sum + total / 2) / total).min(255) as u8;
    }
    target[3] = ((total + 127) / 255) as u8;
}

/// Durchsichtige Bitmap, sRGB, BGRA mit vormultipliziertem Alpha.
fn bitmap(width: u32, height: u32) -> CGContext {
    // SAFETY: Die Konstante ist ein unveränderlicher `CFString` von CoreGraphics.
    let name = unsafe { kCGColorSpaceSRGB };
    let space = CGColorSpace::create_with_name(name).expect("macOS kennt sRGB");
    CGContext::create_bitmap_context(
        None,
        width as usize,
        height as usize,
        8,
        width as usize * 4,
        &space,
        kCGImageAlphaPremultipliedFirst | kCGBitmapByteOrder32Little,
    )
}

/// Zeichnet ab dem Bildpixel `origin`. Zeilen von oben, Format wie `bitmap`.
fn raster<'a>(
    objects: impl IntoIterator<Item = &'a Object>,
    factor: f64,
    origin: (f64, f64),
    zoom: f64,
    width: u32,
    height: u32,
) -> Vec<u8> {
    let mut context = bitmap(width, height);
    // Kantenglättung in Graustufen, und Schrift genau dort, wo `caret` sie misst.
    context.set_should_smooth_fonts(false);
    context.set_allows_font_subpixel_positioning(true);
    context.set_should_subpixel_position_fonts(true);
    context.set_allows_font_subpixel_quantization(false);
    context.set_should_subpixel_quantize_fonts(false);
    // Ab hier Bildpixel mit y nach unten.
    context.translate(0., f64::from(height));
    context.scale(zoom, -zoom);
    context.translate(-origin.0, -origin.1);
    for object in objects {
        draw(&context, object, factor);
    }
    context.data().to_vec()
}

fn draw(context: &CGContext, object: &Object, factor: f64) {
    let [r, g, b] = srgb(object.color).map(|c| f64::from(c) / 255.);
    context.set_fill_color(&CGColor::srgb(r, g, b, 1.));
    match &object.shape {
        Shape::Rect { rect, line } => {
            let half = line * factor / 2.;
            // Zwei Rechtecke statt einer Linie: So bleibt auch eines ohne Breite
            // oder Höhe sichtbar.
            context.begin_path();
            add_polygon(context, &corners(grown(*rect, half)));
            let hole = grown(*rect, -half);
            if hole.w > 0. && hole.h > 0. {
                add_polygon(context, &corners(hole));
            }
            context.eo_fill_path();
        }
        Shape::Arrow { from, to, line } => {
            context.begin_path();
            add_polygon(context, &arrow_outline(*from, *to, *line, factor));
            context.fill_path();
        }
        Shape::Text { at, text, size } => {
            let layout = Layout::new(text, size * factor);
            context.set_text_matrix(&CGAffineTransform::new(1., 0., 0., -1., 0., 0.));
            for (i, (_, line)) in layout.lines.iter().enumerate() {
                context.set_text_position(at.x, at.y + layout.baseline(i));
                line.draw(context);
            }
        }
    }
}

pub fn srgb(color: Color) -> [u8; 3] {
    match color {
        Color::Red => [0xe5, 0x26, 0x1f],
        Color::Orange => [0xf2, 0x8c, 0x1a],
        Color::Yellow => [0xf7, 0xd1, 0x1e],
        Color::Green => [0x2f, 0xa8, 0x4f],
        Color::Blue => [0x1f, 0x6f, 0xe5],
        Color::Violet => [0x8a, 0x3f, 0xfc],
        Color::Black => [0, 0, 0],
        Color::White => [255, 255, 255],
    }
}

fn add_polygon(context: &CGContext, points: &[Point]) {
    let Some((first, rest)) = points.split_first() else {
        return;
    };
    context.move_to_point(first.x, first.y);
    for p in rest {
        context.add_line_to_point(p.x, p.y);
    }
    context.close_path();
}

fn corners(r: Rect) -> [Point; 4] {
    let (x1, y1) = (r.x + r.w, r.y + r.h);
    [(r.x, r.y), (x1, r.y), (x1, y1), (r.x, y1)].map(|(x, y)| Point { x, y })
}

fn grown(r: Rect, by: f64) -> Rect {
    Rect {
        x: r.x - by,
        y: r.y - by,
        w: r.w + 2. * by,
        h: r.h + 2. * by,
    }
}

/// Kleinster Kasten um alle Punkte.
fn around(points: impl IntoIterator<Item = Point>) -> Option<Rect> {
    points
        .into_iter()
        .map(|p| (p.x, p.y, p.x, p.y))
        .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
        .map(|(x0, y0, x1, y1)| Rect {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        })
}

/// Umriss aus Strich und Spitze in einem Zug, damit dazwischen keine Naht entsteht.
/// Leer bei Länge 0, nur die Spitze bei kurzen Pfeilen. `line` in Punkten.
fn arrow_outline(from: Point, to: Point, line: f64, factor: f64) -> Vec<Point> {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let length = dx.hypot(dy);
    if length <= 0. {
        return Vec::new();
    }
    let head = ((4. * line + 6.) * factor).min(length);
    let (half_head, half_line) = (0.4 * head, line * factor / 2.);
    // Punkt `along` vor dem Anfang in Pfeilrichtung, `across` quer dazu.
    let point = |along: f64, across: f64| Point {
        x: from.x + (dx * along - dy * across) / length,
        y: from.y + (dy * along + dx * across) / length,
    };
    let base = length - head;
    let mut outline = vec![point(base, half_head), to, point(base, -half_head)];
    if base > 0. {
        outline.extend([
            point(base, -half_line),
            point(0., -half_line),
            point(0., half_line),
            point(base, half_line),
        ]);
    }
    outline
}

/// Gesetzter Text, `size` ist die Schriftgröße in Bildpixeln.
struct Layout {
    /// Je Zeile das erste Byte und ihr Satz, immer mindestens eine.
    lines: Vec<(usize, CTLine)>,
    ascent: f64,
    line_height: f64,
}

impl Layout {
    fn new(text: &str, size: f64) -> Self {
        let font = system_font(size);
        let mut start = 0;
        let lines = text
            .split('\n')
            .map(|content| {
                let line = (start, set_line(content, &font));
                start += content.len() + 1;
                line
            })
            .collect();
        Layout {
            lines,
            ascent: font.ascent(),
            line_height: line_height(&font),
        }
    }

    fn size(&self) -> (f64, f64) {
        let widths = self
            .lines
            .iter()
            .map(|(_, line)| line.get_typographic_bounds().width);
        (
            widths.fold(0., f64::max),
            self.lines.len() as f64 * self.line_height,
        )
    }

    fn baseline(&self, row: usize) -> f64 {
        row as f64 * self.line_height + self.ascent
    }
}

fn line_height(font: &CTFont) -> f64 {
    font.ascent() + font.descent() + font.leading()
}

fn system_font(size: f64) -> CTFont {
    autoreleasepool(|_| {
        // SAFETY: Die Konstante ist eine unveränderliche Zahl von AppKit.
        let weight = unsafe { NSFontWeightSemibold };
        let font = NSFont::systemFontOfSize_weight(size, weight);
        // SAFETY: `NSFont` und `CTFont` sind laut Apple ohne Umwandlung austauschbar.
        // `font` lebt bis nach dem Aufruf, und der hält das Objekt selbst fest.
        unsafe { CTFont::wrap_under_get_rule(Retained::as_ptr(&font) as CTFontRef) }
    })
}

fn set_line(content: &str, font: &CTFont) -> CTLine {
    let mut string = CFMutableAttributedString::new();
    // CoreText kennt nur Tabstopps bis 336 Pixel, dahinter hätte ein Tab keine Breite
    // und die Einfügemarke bliebe stehen. Als Leerzeichen bleibt die Länge gleich.
    let content = content.replace('\t', " ");
    string.replace_str(&CFString::new(&content), CFRange::init(0, 0));
    let all = CFRange::init(0, string.char_len());
    // SAFETY: Die Namen sind unveränderliche `CFString` von CoreText, und die Werte
    // haben den Typ, den CoreText dafür verlangt.
    unsafe {
        string.set_attribute(all, kCTFontAttributeName, font);
        string.set_attribute(
            all,
            kCTForegroundColorFromContextAttributeName,
            &CFBoolean::true_value(),
        );
    }
    CTLine::new_with_attributed_string(string.as_concrete_TypeRef().cast())
}

#[cfg(test)]
mod tests {
    use image::Rgba;

    use super::*;
    use crate::edit::{Color, PixelRect, Shape};

    const RED: [u8; 4] = [0xe5, 0x26, 0x1f, 255];
    const WHITE: [u8; 4] = [255; 4];
    const CLEAR: [u8; 4] = [0; 4];

    fn area(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }

    fn point(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    fn object(shape: Shape) -> Object {
        Object {
            shape,
            color: Color::Red,
        }
    }

    fn rect(x: f64, y: f64, w: f64, h: f64, line: f64) -> Object {
        object(Shape::Rect {
            rect: area(x, y, w, h),
            line,
        })
    }

    fn arrow(from: Point, to: Point, line: f64) -> Object {
        object(Shape::Arrow { from, to, line })
    }

    fn text(x: f64, y: f64, text: &str, size: f64) -> Object {
        object(Shape::Text {
            at: point(x, y),
            text: text.into(),
            size,
        })
    }

    fn edits(objects: Vec<Object>) -> Edits {
        Edits {
            crop: None,
            objects,
        }
    }

    fn cropped(x: u32, y: u32, w: u32, h: u32, objects: Vec<Object>) -> Edits {
        Edits {
            crop: Some(PixelRect { x, y, w, h }),
            objects,
        }
    }

    fn white(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_pixel(w, h, Rgba(WHITE))
    }

    /// Jedes Pixel anders, mit jeder Deckkraft, auch Farbe unter Deckkraft 0.
    fn pattern(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_fn(w, h, |x, y| {
            Rgba([
                (x * 7) as u8,
                (y * 13) as u8,
                (x + y) as u8,
                (x * 5 + y * 3) as u8,
            ])
        })
    }

    fn all_shapes() -> Vec<Object> {
        vec![
            rect(12.3, 14.7, 150.2, 90.9, 3.),
            Object {
                color: Color::Blue,
                ..arrow(point(20., 100.), point(140.5, 30.2), 5.)
            },
            Object {
                color: Color::Green,
                ..text(30., 40., "Ärger 😀\ngÖl", 20.)
            },
        ]
    }

    /// Kein gefärbtes Pixel liegt ganz außerhalb des Kastens.
    fn assert_inside_bounds(object: &Object, factor: f64, zoom: f64) {
        let b = bounds(object, factor);
        let a = area(
            b.x.floor() - 40.,
            b.y.floor() - 40.,
            b.w.ceil() + 80.,
            b.h.ceil() + 80.,
        );
        let image = layer(std::slice::from_ref(object), factor, a, zoom).unwrap();
        let mut colored = 0;
        for (x, y, p) in image.enumerate_pixels() {
            if p[3] == 0 {
                continue;
            }
            colored += 1;
            let (x, y) = (a.x + x as f64 / zoom, a.y + y as f64 / zoom);
            let size = 1. / zoom;
            assert!(
                x + size > b.x && x < b.x + b.w && y + size > b.y && y < b.y + b.h,
                "{object:?} färbt {x}/{y} außerhalb von {b:?} (Zoom {zoom})"
            );
        }
        assert!(colored > 0, "{object:?}");
    }

    #[test]
    fn rect_line_has_exact_pixels() {
        // Linie 3 bei Faktor 1 um 20,5 deckt 19 bis 22, bei Faktor 2 um 20 deckt sie 17 bis 23.
        for (factor, o, first, last) in [
            (1., rect(20.5, 30.5, 60., 40., 3.), 19, 21),
            (2., rect(20., 30., 60., 40., 3.), 17, 22),
        ] {
            let image = compose(&white(120, 100), &edits(vec![o]), factor).unwrap();
            let row: Vec<u32> = (0..50).filter(|&x| image[(x, 50)].0 != WHITE).collect();
            assert_eq!(row, (first..=last).collect::<Vec<_>>(), "Faktor {factor}");
            for x in row {
                assert_eq!(image[(x, 50)].0, RED, "Faktor {factor}, x {x}");
            }
            let column: Vec<u32> = (0..50).filter(|&y| image[(50, y)].0 != WHITE).collect();
            assert_eq!(column, (first + 10..=last + 10).collect::<Vec<_>>());
            assert_eq!(image[(50, 50)].0, WHITE);
            // Die Ecke ist spitz.
            assert_eq!(image[(first, first + 10)].0, RED);
        }
    }

    #[test]
    fn colors_are_exact_srgb() {
        for (color, rgb) in [
            (Color::Red, [0xe5, 0x26, 0x1f]),
            (Color::Orange, [0xf2, 0x8c, 0x1a]),
            (Color::Yellow, [0xf7, 0xd1, 0x1e]),
            (Color::Green, [0x2f, 0xa8, 0x4f]),
            (Color::Blue, [0x1f, 0x6f, 0xe5]),
            (Color::Violet, [0x8a, 0x3f, 0xfc]),
            (Color::Black, [0, 0, 0]),
            (Color::White, [255, 255, 255]),
        ] {
            let o = Object {
                color,
                ..rect(10., 10., 20., 20., 4.)
            };
            let [r, g, b] = rgb;
            let image = compose(&pattern(40, 40), &edits(vec![o.clone()]), 1.).unwrap();
            assert_eq!(image[(10, 20)].0, [r, g, b, 255], "{color:?}");
            let image = layer(&[o], 1., area(0., 0., 40., 40.), 1.).unwrap();
            assert_eq!(image[(10, 20)].0, [b, g, r, 255], "{color:?}");
        }
    }

    #[test]
    fn rect_smaller_than_its_line_is_filled() {
        for (w, h) in [(0., 0.), (2., 0.), (0., 30.), (3., 3.)] {
            let o = rect(20., 20., w, h, 12.);
            let image = compose(&white(80, 80), &edits(vec![o]), 1.).unwrap();
            assert_eq!(image[(20, 20)].0, RED, "{w} × {h}");
            assert_eq!(image[(14, 14)].0, RED, "{w} × {h}");
            assert_eq!(image[(13, 20)].0, WHITE, "{w} × {h}");
        }
    }

    #[test]
    fn arrow_has_shaft_and_head() {
        // Linie 3: Spitze 18 lang und 14,4 breit, also ab x 82.
        let o = arrow(point(10., 50.), point(100., 50.), 3.);
        let image = compose(&white(120, 100), &edits(vec![o.clone()]), 1.).unwrap();
        let height = |x| (0..100).filter(|&y| image[(x, y)].0 != WHITE).count();
        assert_eq!(height(9), 0);
        assert!((3..=4).contains(&height(40)), "{}", height(40));
        assert!((13..=16).contains(&height(83)), "{}", height(83));
        assert!((1..=2).contains(&height(98)), "{}", height(98));
        assert_eq!(height(101), 0);
        // Keine Naht zwischen Strich und Spitze.
        for x in 11..97 {
            assert_eq!(image[(x, 50)].0, RED, "x {x}");
        }
        let b = bounds(&o, 1.);
        assert!(
            (b.x - 10.).abs() < 1e-6 && (b.w - 90.).abs() < 1e-6,
            "{b:?}"
        );
        assert!(
            (b.y - 42.8).abs() < 1e-6 && (b.h - 14.4).abs() < 1e-6,
            "{b:?}"
        );
    }

    #[test]
    fn head_of_short_arrow_is_not_longer_than_the_arrow() {
        let o = arrow(point(50., 50.), point(60., 50.), 12.);
        let b = bounds(&o, 2.);
        assert!((b.x - 50.).abs() < 1e-6 && (b.w - 10.).abs() < 1e-6);
        assert!((b.h - 8.).abs() < 1e-6, "{b:?}");
        assert_inside_bounds(&o, 2., 1.);
    }

    #[test]
    fn compose_without_objects_keeps_every_pixel() {
        let original = pattern(97, 61);
        assert_eq!(compose(&original, &Edits::default(), 2.).unwrap(), original);
    }

    #[test]
    fn untouched_pixels_stay_identical() {
        let original = pattern(200, 150);
        let objects = all_shapes();
        let drawn = layer(&objects, 1., area(0., 0., 200., 150.), 1.).unwrap();
        let image = compose(&original, &edits(objects), 1.).unwrap();
        let mut touched = 0;
        for (x, y, p) in drawn.enumerate_pixels() {
            if p[3] == 0 {
                assert_eq!(image[(x, y)], original[(x, y)], "{x}/{y}");
            } else {
                touched += 1;
            }
        }
        assert!(touched > 500);
    }

    #[test]
    fn blends_correctly_over_transparent_pixels() {
        // Kante bei 19,5: Spalte 19 ist halb gedeckt.
        let o = rect(21.5, 21.5, 40., 40., 4.);
        let over = |background: [u8; 4]| {
            let original = RgbaImage::from_pixel(80, 80, Rgba(background));
            compose(&original, &edits(vec![o.clone()]), 1.).unwrap()[(19, 40)].0
        };
        let near = |a: [u8; 4], b: [u8; 4]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 2);
        // Über Durchsichtigem bleibt die reine Farbe, die verborgene schlägt nicht durch.
        let p = over([0, 255, 0, 0]);
        assert!(near(p, [0xe5, 0x26, 0x1f, 128]), "{p:?}");
        // Über halbem Schwarz: 0,5 + 0,5 · 0,5 Deckkraft, Farbe zu zwei Dritteln.
        let p = over([0, 0, 0, 128]);
        assert!(near(p, [153, 25, 21, 191]), "{p:?}");
        let p = over(WHITE);
        assert!(near(p, [242, 146, 143, 255]), "{p:?}");
    }

    #[test]
    fn crop_gives_exactly_the_cutout() {
        let original = pattern(100, 80);
        let image = compose(&original, &cropped(13, 17, 31, 22, vec![]), 1.).unwrap();
        assert_eq!(image.dimensions(), (31, 22));
        for (x, y, p) in image.enumerate_pixels() {
            assert_eq!(*p, original[(x + 13, y + 17)]);
        }
        let whole = compose(&pattern(200, 150), &edits(all_shapes()), 1.).unwrap();
        let image = compose(
            &pattern(200, 150),
            &cropped(25, 33, 90, 50, all_shapes()),
            1.,
        )
        .unwrap();
        assert_eq!(image.dimensions(), (90, 50));
        for (x, y, p) in image.enumerate_pixels() {
            let q = whole[(x + 25, y + 33)];
            // Schräge Kanten glättet CoreGraphics je nach Lage in der Bitmap um bis zu
            // 3 Stufen anders.
            assert!(
                p.0.iter().zip(q.0).all(|(a, b)| a.abs_diff(b) <= 4),
                "{x}/{y}: {p:?} {q:?}"
            );
        }
    }

    #[test]
    fn crop_is_limited_to_the_image() {
        let image = compose(&white(50, 40), &cropped(45, 30, 100, 100, vec![]), 1.).unwrap();
        assert_eq!(image.dimensions(), (5, 10));
        // Das ganze Bild auszugeben könnte Weggeschnittenes verraten.
        assert!(compose(&white(50, 40), &cropped(50, 0, 10, 10, vec![]), 1.).is_err());
    }

    #[test]
    fn objects_over_the_edge_and_outside() {
        let original = pattern(60, 60);
        let o = rect(-20., -20., 40., 40., 4.);
        let image = compose(&original, &edits(vec![o]), 1.).unwrap();
        assert_eq!(image.dimensions(), (60, 60));
        assert_eq!(image[(20, 5)].0, RED);
        assert_eq!(image[(5, 5)], original[(5, 5)]);
        let outside = vec![
            rect(100., 100., 20., 20., 4.),
            rect(-90., 10., 20., 20., 4.),
            arrow(point(-50., -50.), point(-10., -10.), 3.),
            text(10., 500., "weg", 20.),
        ];
        assert_eq!(compose(&original, &edits(outside), 1.).unwrap(), original);
        // Umschließt das Bild, ohne es zu berühren.
        let around = rect(-1e12, -1e12, 2e12, 2e12, 4.);
        assert_eq!(
            compose(&original, &edits(vec![around]), 1.).unwrap(),
            original
        );
        let across = arrow(point(-1e7, 30.), point(1e7, 30.), 4.);
        let image = compose(&original, &edits(vec![across]), 1.).unwrap();
        assert_eq!(image[(30, 30)].0, RED);
    }

    #[test]
    fn layer_and_compose_agree() {
        for factor in [1., 2.] {
            let objects = all_shapes();
            let image = layer(&objects, factor, area(0., 0., 300., 200.), 1.).unwrap();
            let composed = compose(&white(300, 200), &edits(objects), factor).unwrap();
            for (x, y, p) in image.enumerate_pixels() {
                let [b, g, r, a] = p.0.map(u32::from);
                let over_white = [r, g, b].map(|c| (c * a + 255 * (255 - a) + 127) / 255);
                for (i, expected) in over_white.into_iter().enumerate() {
                    let got = u32::from(composed[(x, y)][i]);
                    assert!(got.abs_diff(expected) <= 2, "{x}/{y}: {got} {expected}");
                }
            }
        }
    }

    #[test]
    fn layer_follows_area_and_zoom() {
        let o = [rect(20., 30., 60., 40., 4.)];
        let image = layer(&o, 1., area(10., 20., 100., 80.), 2.).unwrap();
        assert_eq!(image.dimensions(), (200, 160));
        // Linie von 18 bis 22, also ab (18 − 10) · 2.
        let row: Vec<u32> = (0..100).filter(|&x| image[(x, 60)].0 != CLEAR).collect();
        assert_eq!(row, (16..24).collect::<Vec<_>>());
        // Rechenreste erzeugen keine zusätzliche Spalte.
        let image = layer(&o, 1., area(0., 0., 10., 10.), 1.1).unwrap();
        assert_eq!(image.dimensions(), (11, 11));
        let image = layer(&o, 1., area(0., 0., 0.2, 10.5), 1.).unwrap();
        assert_eq!(image.dimensions(), (1, 11));
    }

    #[test]
    fn empty_or_absurd_layer_is_none() {
        let o = [rect(0., 0., 10., 10., 3.)];
        for (a, zoom) in [
            (area(0., 0., 0., 10.), 1.),
            (area(0., 0., 10., 0.), 1.),
            (area(0., 0., 10., 10.), 0.),
            (area(0., 0., 10., 10.), f64::NAN),
            (area(0., 0., 1e12, 1e12), 1.),
            (area(0., 0., f64::INFINITY, 5.), 1.),
        ] {
            assert!(layer(&o, 1., a, zoom).is_none(), "{a:?} {zoom}");
        }
    }

    #[test]
    fn text_draws_inside_its_box() {
        let o = text(30., 25., "Ärger 😀", 20.);
        for factor in [1., 2.] {
            let (w, h) = text_size("Ärger 😀", 20., factor);
            assert!(w > 60. * factor && h > 20. * factor, "{w} × {h}");
            let image = layer(
                std::slice::from_ref(&o),
                factor,
                area(30., 25., w.floor(), h.floor()),
                1.,
            )
            .unwrap();
            let red = image.pixels().filter(|p| p.0 == [0x1f, 0x26, 0xe5, 255]);
            assert!(red.count() > 50);
            // Das Emoji behält seine Farben: Gelb in BGRA.
            let yellow = image
                .pixels()
                .filter(|p| p[0] < 120 && p[1] > 150 && p[2] > 200 && p[3] == 255);
            assert!(yellow.count() > 50);
        }
    }

    #[test]
    fn nothing_is_drawn_outside_bounds() {
        for factor in [1., 2.] {
            for zoom in [0.37, 1., 2.5] {
                for o in all_shapes() {
                    assert_inside_bounds(&o, factor, zoom);
                }
                for t in [
                    "Ärger 😀",
                    "jÇ\n\nŵ/f",
                    "Z\u{30a}\u{30a}\u{327}\u{327}",
                    "ประเทศที่",
                    "👩‍👩‍👧🇩🇪",
                ] {
                    assert_inside_bounds(&text(10.4, 20.7, t, 40.), factor, zoom);
                }
            }
        }
    }

    #[test]
    fn text_size_counts_lines_and_scales_by_font_size() {
        let (w, h) = text_size("Hallo", 20., 1.);
        assert_eq!(text_size("Hallo\n", 20., 1.), (w, 2. * h));
        assert_eq!(text_size("\n\nHallo", 20., 1.), (w, 3. * h));
        assert_eq!(text_size("", 20., 1.), (0., h));
        assert!(text_size("Hallo ", 20., 1.).0 > w);
        for t in ["", "Ärger 😀\nx"] {
            for factor in [1., 1.5, 2.] {
                assert_eq!(text_size(t, 20., factor), text_size(t, 20. * factor, 1.));
            }
        }
    }

    #[test]
    fn caret_and_index_at_are_inverse() {
        let clusters = [
            "Ä",
            "r",
            "g",
            " ",
            "😀",
            "\n",
            "f",
            "i",
            "\n",
            "\n",
            "Ö",
            "e\u{301}",
            "👩‍👩‍👧",
            "🇩🇪",
            "\t",
            "x",
            " ",
        ];
        let text = clusters.concat();
        for (points, factor) in [(12., 1.), (20., 1.), (20., 2.), (64., 2.), (17., 1.3)] {
            let mut index = 0;
            let mut boundaries = vec![0];
            for c in clusters {
                index += c.len();
                boundaries.push(index);
            }
            let line_height = text_size("", points, factor).1;
            for &i in &boundaries {
                let (at, height) = caret(&text, points, factor, i);
                assert_eq!(height, line_height);
                assert_eq!(index_at(&text, points, factor, at), i, "Index {i}, {at:?}");
                let line = text[..i].matches('\n').count() as f64;
                assert!((at.y - line * height).abs() < 1e-9);
            }
            // Überall kommt eine Grenze heraus, nie das Innere eines Emoji.
            for y in -1..6 {
                for x in -5..300 {
                    let at = point(x as f64 * 0.7, y as f64 * line_height);
                    let i = index_at(&text, points, factor, at);
                    assert!(boundaries.contains(&i), "{at:?} gibt {i}");
                }
            }
        }
    }

    #[test]
    fn caret_handles_any_index() {
        assert_eq!(caret("", 20., 1., 0).0, point(0., 0.));
        assert_eq!(index_at("", 20., 1., point(50., 50.)), 0);
        let end = caret("a😀", 20., 1., 5);
        assert_eq!(caret("a😀", 20., 1., 99), end);
        assert_eq!(end.0.x, text_size("a😀", 20., 1.).0);
        assert_eq!(caret("a😀", 20., 1., 3), caret("a😀", 20., 1., 1));
        assert_eq!(index_at("ab\ncd", 20., 1., point(1e9, 1e9)), 5);
        assert_eq!(index_at("ab\ncd", 20., 1., point(-1e9, -1e9)), 0);
    }

    #[test]
    fn degenerate_objects_do_not_crash() {
        let original = pattern(40, 40);
        for (o, blank) in [
            (arrow(point(10., 10.), point(10., 10.), 3.), true),
            (rect(10., 10., 0., 0., 3.), false),
            (text(10., 10., "", 20.), true),
            (text(10., 10., "\n", 20.), true),
        ] {
            let b = bounds(&o, 2.);
            layer(std::slice::from_ref(&o), 2., b, 1.);
            let image = compose(&original, &edits(vec![o.clone()]), 2.).unwrap();
            assert_eq!(image == original, blank, "{o:?}");
        }
        let empty = RgbaImage::new(0, 0);
        let image = compose(&empty, &edits(all_shapes()), 1.).unwrap();
        assert_eq!(image.dimensions(), (0, 0));
    }

    #[test]
    fn works_on_background_threads() {
        let expected = compose(&white(200, 150), &edits(all_shapes()), 1.).unwrap();
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    for _ in 0..5 {
                        let image = compose(&white(200, 150), &edits(all_shapes()), 1.).unwrap();
                        assert_eq!(image, expected);
                    }
                });
            }
        });
    }
}
