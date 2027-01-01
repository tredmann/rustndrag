//! Treffen, Griffe, Verschieben und Ziehen von Objekten und Zuschnittrahmen.
//! Reine Rechnung auf Pixeln des Originals.

use super::{Object, PixelRect, Point, Rect, Shape};

/// Kleinste Kantenlänge des Zuschnitts in Pixeln.
pub const MIN_CROP: u32 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handle {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
    From,
    To,
}

/// Griffe eines Objekts: Rechteck 8, Pfeil 2, Text keine.
pub fn handles(shape: &Shape) -> Vec<(Handle, Point)> {
    match shape {
        Shape::Rect { rect: r, .. } => {
            let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.w, r.y + r.h);
            let (mx, my) = (r.x + r.w / 2., r.y + r.h / 2.);
            vec![
                (Handle::TopLeft, Point { x: x0, y: y0 }),
                (Handle::Top, Point { x: mx, y: y0 }),
                (Handle::TopRight, Point { x: x1, y: y0 }),
                (Handle::Right, Point { x: x1, y: my }),
                (Handle::BottomRight, Point { x: x1, y: y1 }),
                (Handle::Bottom, Point { x: mx, y: y1 }),
                (Handle::BottomLeft, Point { x: x0, y: y1 }),
                (Handle::Left, Point { x: x0, y: my }),
            ]
        }
        Shape::Arrow { from, to, .. } => vec![(Handle::From, *from), (Handle::To, *to)],
        Shape::Text { .. } => vec![],
    }
}

/// Oberstes Objekt unter `at`. Ein Rechteck zählt nur an seiner Linie, ein
/// Pfeil an seiner Strecke, jeweils mit `slack` Spielraum; Text in seinem
/// Kasten. `text_size` misst (Text, Schriftgröße in Bildpixeln) und liefert
/// Breite und Höhe in Bildpixeln. Linien und Schrift zählen mal `factor`.
pub fn hit(
    objects: &[Object],
    at: Point,
    slack: f64,
    text_size: &dyn Fn(&str, f64) -> (f64, f64),
    factor: f64,
) -> Option<usize> {
    objects.iter().rposition(|o| match &o.shape {
        Shape::Rect { rect: r, line } => {
            let t = line * factor / 2. + slack;
            let outside =
                at.x < r.x - t || at.x > r.x + r.w + t || at.y < r.y - t || at.y > r.y + r.h + t;
            let (ix0, ix1, iy0, iy1) = (r.x + t, r.x + r.w - t, r.y + t, r.y + r.h - t);
            let inside =
                ix0 < ix1 && iy0 < iy1 && at.x > ix0 && at.x < ix1 && at.y > iy0 && at.y < iy1;
            !outside && !inside
        }
        Shape::Arrow { from, to, line } => {
            dist_to_segment(at, *from, *to) <= line * factor / 2. + slack
        }
        Shape::Text {
            at: pos,
            text,
            size,
        } => {
            let (w, h) = text_size(text, size * factor);
            at.x >= pos.x && at.x <= pos.x + w && at.y >= pos.y && at.y <= pos.y + h
        }
    })
}

pub fn moved(shape: &Shape, dx: f64, dy: f64) -> Shape {
    let mv = |p: &Point| Point {
        x: p.x + dx,
        y: p.y + dy,
    };
    match shape {
        Shape::Rect { rect, line } => Shape::Rect {
            rect: Rect {
                x: rect.x + dx,
                y: rect.y + dy,
                ..*rect
            },
            line: *line,
        },
        Shape::Arrow { from, to, line } => Shape::Arrow {
            from: mv(from),
            to: mv(to),
            line: *line,
        },
        Shape::Text { at, text, size } => Shape::Text {
            at: mv(at),
            text: text.clone(),
            size: *size,
        },
    }
}

/// Zieht einen Griff nach `to`. Über die Gegenseite hinaus gezogen bleibt das
/// Rechteck gültig (positive Maße). `constrain`: Quadrat am Eckgriff, 45°-
/// Schritte am Pfeil.
pub fn dragged(shape: &Shape, handle: Handle, to: Point, constrain: bool) -> Shape {
    match shape {
        Shape::Rect { rect: r, line } => {
            let (sx, sy) = sides(handle);
            if (sx, sy) == (0, 0) {
                return shape.clone();
            }
            let (mut x0, mut y0, mut x1, mut y1) = (r.x, r.y, r.x + r.w, r.y + r.h);
            if constrain && sx != 0 && sy != 0 {
                // Die Gegenecke bleibt stehen, die gezogene folgt als Quadrat.
                let fixed = Point {
                    x: if sx < 0 { x1 } else { x0 },
                    y: if sy < 0 { y1 } else { y0 },
                };
                return Shape::Rect {
                    rect: drawn_rect(fixed, to, true),
                    line: *line,
                };
            }
            match sx {
                -1 => x0 = to.x,
                1 => x1 = to.x,
                _ => {}
            }
            match sy {
                -1 => y0 = to.y,
                1 => y1 = to.y,
                _ => {}
            }
            Shape::Rect {
                rect: drawn_rect(Point { x: x0, y: y0 }, Point { x: x1, y: y1 }, false),
                line: *line,
            }
        }
        Shape::Arrow {
            from,
            to: end,
            line,
        } => {
            let (mut f, mut e) = (*from, *end);
            match handle {
                Handle::From => f = if constrain { snapped(e, to) } else { to },
                Handle::To => e = if constrain { snapped(f, to) } else { to },
                _ => {}
            }
            Shape::Arrow {
                from: f,
                to: e,
                line: *line,
            }
        }
        Shape::Text { .. } => shape.clone(),
    }
}

/// Rechteck zwischen zwei Ecken in beliebiger Richtung, optional quadratisch.
pub fn drawn_rect(from: Point, to: Point, square: bool) -> Rect {
    let (mut dx, mut dy) = (to.x - from.x, to.y - from.y);
    if square {
        let side = dx.abs().max(dy.abs());
        dx = if dx < 0. { -side } else { side };
        dy = if dy < 0. { -side } else { side };
    }
    Rect {
        x: from.x.min(from.x + dx),
        y: from.y.min(from.y + dy),
        w: dx.abs(),
        h: dy.abs(),
    }
}

/// `to` auf den nächsten 45°-Schritt um `from` gedreht, Länge bleibt.
pub fn snapped(from: Point, to: Point) -> Point {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let len = dx.hypot(dy);
    if len == 0. {
        return to;
    }
    let step = std::f64::consts::FRAC_PI_4;
    let angle = (dy.atan2(dx) / step).round() * step;
    Point {
        x: from.x + len * angle.cos(),
        y: from.y + len * angle.sin(),
    }
}

/// Nächste Lage einer Rechteckkante, deren Linie `width` Bildpixel breit ist, ohne
/// angebrochene Pixel: ganze Koordinaten bei gerader, halbe bei ungerader Breite.
/// Eine gebrochene Breite zählt wie die nächste ganze.
pub fn sharp(at: f64, width: f64) -> f64 {
    // Genau dazwischen geht es einmal auf und einmal ab. So wandert nichts, wenn
    // die Linie mehrmals wechselt.
    if width.round() % 2. == 0. {
        (at + 0.5).floor()
    } else {
        at.ceil() - 0.5
    }
}

/// Das Rechteck mit scharfer Linie, anderes bleibt, wie es ist.
pub fn sharpened(shape: &Shape, factor: f64) -> Shape {
    let Shape::Rect { rect: r, line } = shape else {
        return shape.clone();
    };
    let snap = |x, y| Point {
        x: sharp(x, line * factor),
        y: sharp(y, line * factor),
    };
    Shape::Rect {
        rect: drawn_rect(snap(r.x, r.y), snap(r.x + r.w, r.y + r.h), false),
        line: *line,
    }
}

/// Um wie viel `to` gegenüber `from` verschoben ist. `None`, wenn sich noch etwas
/// anderes unterscheidet.
pub fn shift(from: &Object, to: &Object) -> Option<Point> {
    let start = |shape: &Shape| match shape {
        Shape::Rect { rect, .. } => Point {
            x: rect.x,
            y: rect.y,
        },
        Shape::Arrow { from, .. } => *from,
        Shape::Text { at, .. } => *at,
    };
    let (a, b) = (start(&from.shape), start(&to.shape));
    let by = Point {
        x: b.x - a.x,
        y: b.y - a.y,
    };
    // Verschieben rundet, deshalb nicht ganz genau.
    let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
    let same = match (&from.shape, &to.shape) {
        (
            Shape::Rect { rect: a, line },
            Shape::Rect {
                rect: b,
                line: other,
            },
        ) => line == other && near(a.w, b.w) && near(a.h, b.h),
        (
            Shape::Arrow { to: a, line, .. },
            Shape::Arrow {
                to: b, line: other, ..
            },
        ) => line == other && near(a.x + by.x, b.x) && near(a.y + by.y, b.y),
        (
            Shape::Text { text: a, size, .. },
            Shape::Text {
                text: b,
                size: other,
                ..
            },
        ) => size == other && a == b,
        _ => false,
    };
    (same && from.color == to.color).then_some(by)
}

/// Zieht einen Griff des Zuschnitts. Der Rahmen bleibt im Bild und ist
/// mindestens `MIN_CROP` groß, bei kleinerem Bild so groß wie das Bild.
pub fn dragged_crop(
    crop: PixelRect,
    handle: Handle,
    to: Point,
    width: u32,
    height: u32,
) -> PixelRect {
    let (sx, sy) = sides(handle);
    let (mut x0, mut x1) = (crop.x as f64, (crop.x as f64 + crop.w as f64));
    let (mut y0, mut y1) = (crop.y as f64, (crop.y as f64 + crop.h as f64));
    if sx < 0 {
        (x0, x1) = crop_axis(x1, to.x, width);
    } else if sx > 0 {
        (x0, x1) = crop_axis(x0, to.x, width);
    }
    if sy < 0 {
        (y0, y1) = crop_axis(y1, to.y, height);
    } else if sy > 0 {
        (y0, y1) = crop_axis(y0, to.y, height);
    }
    PixelRect {
        x: x0 as u32,
        y: y0 as u32,
        w: (x1 - x0) as u32,
        h: (y1 - y0) as u32,
    }
}

/// Wie `dragged_crop`, am Eckgriff aber als Quadrat, so groß wie der Platz reicht.
pub fn square_crop(
    crop: PixelRect,
    handle: Handle,
    to: Point,
    width: u32,
    height: u32,
) -> PixelRect {
    let (sx, sy) = sides(handle);
    if sx == 0 || sy == 0 {
        return dragged_crop(crop, handle, to, width, height);
    }
    // Die Gegenecke bleibt stehen.
    let opposite = |side: i8, start: u32, length: u32| {
        f64::from(start) + if side < 0 { f64::from(length) } else { 0. }
    };
    let fixed = Point {
        x: opposite(sx, crop.x, crop.w),
        y: opposite(sy, crop.y, crop.h),
    };
    let (dx, dy) = (to.x - fixed.x, to.y - fixed.y);
    let room = |way: f64, at: f64, size: u32| if way < 0. { at } else { f64::from(size) - at };
    let side = (dx.abs().max(dy.abs()))
        .min(room(dx, fixed.x, width))
        .min(room(dy, fixed.y, height));
    let corner = Point {
        x: fixed.x + side.copysign(dx),
        y: fixed.y + side.copysign(dy),
    };
    dragged_crop(crop, handle, corner, width, height)
}

/// Verschiebt den Rahmen, ohne dass er das Bild verlässt.
pub fn moved_crop(crop: PixelRect, dx: f64, dy: f64, width: u32, height: u32) -> PixelRect {
    let w = crop.w.min(width);
    let h = crop.h.min(height);
    let place =
        |pos: u32, d: f64, room: u32| (pos as f64 + d).round().clamp(0., room as f64) as u32;
    PixelRect {
        x: place(crop.x, dx, width - w),
        y: place(crop.y, dy, height - h),
        w,
        h,
    }
}

/// Welche Kanten ein Griff bewegt: -1 links/oben, 1 rechts/unten, 0 keine.
fn sides(handle: Handle) -> (i8, i8) {
    match handle {
        Handle::TopLeft => (-1, -1),
        Handle::Top => (0, -1),
        Handle::TopRight => (1, -1),
        Handle::Right => (1, 0),
        Handle::BottomRight => (1, 1),
        Handle::Bottom => (0, 1),
        Handle::BottomLeft => (-1, 1),
        Handle::Left => (-1, 0),
        Handle::From | Handle::To => (0, 0),
    }
}

fn dist_to_segment(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0. {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / len2).clamp(0., 1.)
    } else {
        0.
    };
    (p.x - (a.x + t * dx)).hypot(p.y - (a.y + t * dy))
}

/// Eine Achse des Zuschnitts: feste Kante `fixed`, gezogene Kante bei `moved`.
/// Liefert (klein, groß) im Bild mit mindestens `MIN_CROP` Länge, bei kleinem
/// Bild mit der Bildlänge.
fn crop_axis(fixed: f64, moved: f64, size: u32) -> (f64, f64) {
    let dim = size as f64;
    let min = MIN_CROP.min(size) as f64;
    let fixed = fixed.clamp(0., dim);
    let moved = moved.round().clamp(0., dim);
    let (mut lo, mut hi) = (fixed.min(moved), fixed.max(moved));
    if hi - lo < min {
        if moved >= fixed {
            hi = (fixed + min).min(dim);
            lo = hi - min;
        } else {
            lo = (fixed - min).max(0.);
            hi = lo + min;
        }
    }
    (lo, hi)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Color;

    fn p(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    fn rect_obj(x: f64, y: f64, w: f64, h: f64, line: f64) -> Object {
        Object {
            shape: Shape::Rect {
                rect: Rect { x, y, w, h },
                line,
            },
            color: Color::Red,
        }
    }

    fn arrow_obj(from: Point, to: Point, line: f64) -> Object {
        Object {
            shape: Shape::Arrow { from, to, line },
            color: Color::Red,
        }
    }

    fn text_obj(at: Point, text: &str, size: f64) -> Object {
        Object {
            shape: Shape::Text {
                at,
                text: text.into(),
                size,
            },
            color: Color::Red,
        }
    }

    /// Jedes Zeichen halb so breit wie die Schrift hoch, Zeilenhöhe = Größe.
    fn measure(text: &str, size: f64) -> (f64, f64) {
        let w = text.lines().map(|l| l.chars().count()).max().unwrap_or(0) as f64 * size / 2.;
        (w, text.lines().count().max(1) as f64 * size)
    }

    fn rect_of(s: &Shape) -> Rect {
        match s {
            Shape::Rect { rect, .. } => *rect,
            _ => panic!("kein Rechteck"),
        }
    }

    fn arrow_of(s: &Shape) -> (Point, Point) {
        match s {
            Shape::Arrow { from, to, .. } => (*from, *to),
            _ => panic!("kein Pfeil"),
        }
    }

    fn assert_close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} != {b}");
    }

    // --- Treffen ---

    #[test]
    fn rect_is_hit_only_on_its_line() {
        // Linie 4 Punkte bei Faktor 2: 8 Pixel breit, halbe Breite 4, Spielraum 6.
        let objs = [rect_obj(100., 100., 200., 200., 4.)];
        let hit_at = |x, y| hit(&objs, p(x, y), 6., &measure, 2.);
        assert_eq!(hit_at(200., 200.), None, "Mitte");
        assert_eq!(hit_at(100., 200.), Some(0), "auf der Linie");
        assert_eq!(hit_at(110., 200.), Some(0), "innen an der Grenze");
        assert_eq!(hit_at(90., 200.), Some(0), "außen an der Grenze");
        assert_eq!(hit_at(110.5, 200.), None, "knapp innen daneben");
        assert_eq!(hit_at(89.5, 200.), None, "knapp außen daneben");
        assert_eq!(hit_at(200., 110.), Some(0));
        assert_eq!(hit_at(310., 300.), Some(0), "Ecke außen");
    }

    #[test]
    fn small_rect_is_hit_everywhere() {
        let objs = [rect_obj(10., 10., 4., 4., 3.)];
        assert_eq!(hit(&objs, p(12., 12.), 6., &measure, 1.), Some(0));
    }

    #[test]
    fn top_object_wins() {
        let objs = [
            rect_obj(0., 0., 100., 100., 3.),
            rect_obj(0., 0., 100., 100., 3.),
            arrow_obj(p(0., 0.), p(0., 100.), 3.),
        ];
        assert_eq!(hit(&objs, p(0., 50.), 6., &measure, 1.), Some(2));
        assert_eq!(hit(&objs, p(100., 50.), 6., &measure, 1.), Some(1));
        assert_eq!(hit(&[], p(0., 0.), 6., &measure, 1.), None);
    }

    #[test]
    fn arrow_is_hit_along_its_segment() {
        let objs = [arrow_obj(p(0., 0.), p(100., 0.), 4.)];
        let hit_at = |x, y| hit(&objs, p(x, y), 6., &measure, 1.);
        assert_eq!(hit_at(50., 8.), Some(0));
        assert_eq!(hit_at(50., 8.5), None);
        assert_eq!(hit_at(-8., 0.), Some(0), "hinter dem Anfang, im Spielraum");
        assert_eq!(hit_at(-9., 0.), None);
        assert_eq!(hit_at(100., -8.), Some(0));
    }

    #[test]
    fn zero_length_arrow_does_not_panic() {
        let objs = [arrow_obj(p(5., 5.), p(5., 5.), 3.)];
        assert_eq!(hit(&objs, p(5., 5.), 6., &measure, 1.), Some(0));
        assert_eq!(hit(&objs, p(50., 50.), 6., &measure, 1.), None);
    }

    #[test]
    fn text_is_hit_inside_its_box() {
        // Größe 10 Punkte bei Faktor 2: Schrift 20 Pixel; "ab" ist 20 breit, 20 hoch.
        let objs = [text_obj(p(100., 100.), "ab", 10.)];
        let hit_at = |x, y| hit(&objs, p(x, y), 0., &measure, 2.);
        assert_eq!(hit_at(110., 110.), Some(0));
        assert_eq!(hit_at(100., 100.), Some(0), "linke obere Ecke");
        assert_eq!(hit_at(121., 110.), None);
        assert_eq!(hit_at(110., 121.), None);
        assert_eq!(hit_at(99., 110.), None);
    }

    #[test]
    fn hit_survives_degenerate_input() {
        let objs = [
            rect_obj(0., 0., 0., 0., 0.),
            text_obj(p(0., 0.), "", 0.),
            arrow_obj(p(1e300, 1e300), p(-1e300, -1e300), 3.),
        ];
        let _ = hit(&objs, p(0., 0.), 0., &measure, 0.);
        let _ = hit(&objs, p(1e300, -1e300), 6., &measure, 2.);
    }

    // --- Griffe ---

    #[test]
    fn handle_counts_and_positions() {
        let r = Shape::Rect {
            rect: Rect {
                x: 10.,
                y: 20.,
                w: 100.,
                h: 50.,
            },
            line: 3.,
        };
        let hs = handles(&r);
        assert_eq!(hs.len(), 8);
        let at = |h| hs.iter().find(|(k, _)| *k == h).unwrap().1;
        assert_eq!(at(Handle::TopLeft), p(10., 20.));
        assert_eq!(at(Handle::Top), p(60., 20.));
        assert_eq!(at(Handle::TopRight), p(110., 20.));
        assert_eq!(at(Handle::Right), p(110., 45.));
        assert_eq!(at(Handle::BottomRight), p(110., 70.));
        assert_eq!(at(Handle::Bottom), p(60., 70.));
        assert_eq!(at(Handle::BottomLeft), p(10., 70.));
        assert_eq!(at(Handle::Left), p(10., 45.));

        let a = Shape::Arrow {
            from: p(1., 2.),
            to: p(3., 4.),
            line: 3.,
        };
        assert_eq!(
            handles(&a),
            vec![(Handle::From, p(1., 2.)), (Handle::To, p(3., 4.))]
        );
        let t = text_obj(p(0., 0.), "x", 20.).shape;
        assert!(handles(&t).is_empty());
    }

    // --- Verschieben und Ziehen ---

    #[test]
    fn moved_shifts_every_shape() {
        let r = rect_obj(1., 2., 3., 4., 3.).shape;
        assert_eq!(
            rect_of(&moved(&r, 10., -1.)),
            Rect {
                x: 11.,
                y: 1.,
                w: 3.,
                h: 4.
            }
        );
        let a = arrow_obj(p(0., 0.), p(5., 5.), 3.).shape;
        assert_eq!(arrow_of(&moved(&a, 1., 2.)), (p(1., 2.), p(6., 7.)));
        let t = text_obj(p(3., 3.), "hi", 20.).shape;
        match moved(&t, 2., 2.) {
            Shape::Text { at, text, size } => {
                assert_eq!((at, text.as_str(), size), (p(5., 5.), "hi", 20.))
            }
            _ => panic!(),
        }
    }

    #[test]
    fn dragging_across_the_opposite_side_keeps_positive_size() {
        let r = rect_obj(100., 100., 50., 50., 3.).shape;
        let d = rect_of(&dragged(&r, Handle::TopLeft, p(200., 220.), false));
        assert_eq!(
            d,
            Rect {
                x: 150.,
                y: 150.,
                w: 50.,
                h: 70.
            }
        );
        let d = rect_of(&dragged(&r, Handle::Right, p(20., 999.), false));
        assert_eq!(
            d,
            Rect {
                x: 20.,
                y: 100.,
                w: 80.,
                h: 50.
            },
            "Kantengriff ändert nur eine Achse"
        );
        let d = rect_of(&dragged(&r, Handle::Bottom, p(0., 40.), false));
        assert_eq!(
            d,
            Rect {
                x: 100.,
                y: 40.,
                w: 50.,
                h: 60.
            }
        );
    }

    #[test]
    fn constrained_corner_drag_gives_a_square() {
        let r = rect_obj(100., 100., 50., 50., 3.).shape;
        let d = rect_of(&dragged(&r, Handle::BottomRight, p(300., 180.), true));
        assert_eq!(
            d,
            Rect {
                x: 100.,
                y: 100.,
                w: 200.,
                h: 200.
            }
        );
        // Über die Gegenseite: Quadrat nach links oben.
        let d = rect_of(&dragged(&r, Handle::BottomRight, p(40., 90.), true));
        assert_eq!(
            d,
            Rect {
                x: 40.,
                y: 40.,
                w: 60.,
                h: 60.
            }
        );
    }

    #[test]
    fn arrow_handles_move_and_snap() {
        let a = arrow_obj(p(0., 0.), p(100., 0.), 3.).shape;
        let d = dragged(&a, Handle::To, p(30., 40.), false);
        assert_eq!(arrow_of(&d), (p(0., 0.), p(30., 40.)));
        let d = dragged(&a, Handle::From, p(-5., 5.), false);
        assert_eq!(arrow_of(&d), (p(-5., 5.), p(100., 0.)));
        let (f, t) = arrow_of(&dragged(&a, Handle::To, p(100., 20.), true));
        assert_eq!(f, p(0., 0.));
        assert_close(t.y, 0.);
        assert_close(t.x, (100f64 * 100. + 20. * 20.).sqrt());
    }

    #[test]
    fn dragging_a_foreign_handle_changes_nothing() {
        let r = rect_obj(0., 0., 5., 5., 3.).shape;
        assert_eq!(dragged(&r, Handle::From, p(9., 9.), false), r);
        let t = text_obj(p(0., 0.), "x", 20.).shape;
        assert_eq!(dragged(&t, Handle::Top, p(9., 9.), true), t);
    }

    #[test]
    fn drawn_rect_in_all_directions() {
        let want = Rect {
            x: 10.,
            y: 20.,
            w: 30.,
            h: 40.,
        };
        assert_eq!(drawn_rect(p(10., 20.), p(40., 60.), false), want);
        assert_eq!(drawn_rect(p(40., 60.), p(10., 20.), false), want);
        assert_eq!(drawn_rect(p(40., 20.), p(10., 60.), false), want);
        assert_eq!(drawn_rect(p(10., 60.), p(40., 20.), false), want);
    }

    #[test]
    fn drawn_square_follows_the_drag_direction() {
        let sq = |to| drawn_rect(p(100., 100.), to, true);
        let r = |x, y, s| Rect { x, y, w: s, h: s };
        assert_eq!(sq(p(150., 130.)), r(100., 100., 50.));
        assert_eq!(sq(p(70., 130.)), r(70., 100., 30.));
        assert_eq!(sq(p(130., 40.)), r(100., 40., 60.));
        assert_eq!(sq(p(60., 50.)), r(50., 50., 50.));
    }

    #[test]
    fn snapped_uses_45_degree_steps_and_keeps_length() {
        let from = p(10., 10.);
        let t = snapped(from, p(110., 20.));
        assert_close(t.x, 10. + (100f64 * 100. + 10. * 10.).sqrt());
        assert_close(t.y, 10.);
        let t = snapped(from, p(60., 80.));
        let len = (50f64 * 50. + 70. * 70.).sqrt();
        assert_close(t.x - 10., len / 2f64.sqrt());
        assert_close(t.y - 10., len / 2f64.sqrt());
        let t = snapped(from, p(10., -90.));
        assert_close(t.x, 10.);
        assert_close(t.y, -90.);
        assert_eq!(snapped(from, from), from);
    }

    // --- Scharfe Linien ---

    #[test]
    fn edges_lie_on_whole_or_half_pixels_depending_on_the_line() {
        for (at, width, expected) in [
            (10.2, 6., 10.),
            (10.7, 6., 11.),
            (-3.4, 2., -3.),
            (10.2, 3., 10.5),
            (10.9, 1., 10.5),
            (-0.2, 5., -0.5),
            (10.5, 3., 10.5),
            (10., 4., 10.),
            // Keine ganzen Pixel: wie die nächste ganze Breite.
            (10.2, 1.1, 10.5),
            (10.2, 2.2, 10.),
        ] {
            assert_eq!(sharp(at, width), expected, "{at} bei {width}");
        }
    }

    #[test]
    fn sharpened_rect_covers_whole_pixels_for_every_line() {
        for factor in [1., 2.] {
            for line in crate::edit::LINES {
                let shape = rect_obj(10.3, 20.6, 49.9, 30.2, line).shape;
                let r = rect_of(&sharpened(&shape, factor));
                let half = line * factor / 2.;
                for edge in [r.x, r.y, r.x + r.w, r.y + r.h] {
                    assert_eq!((edge - half).fract(), 0., "{r:?}, {line} mal {factor}");
                    assert_eq!((edge + half).fract(), 0., "{r:?}, {line} mal {factor}");
                }
                assert!((r.x - 10.3).abs() <= 0.5 && (r.y - 20.6).abs() <= 0.5);
            }
        }
    }

    #[test]
    fn changing_the_line_back_and_forth_does_not_move_the_rect() {
        let start = rect_obj(10.5, 20.5, 50., 30., 1.).shape;
        let mut shape = start.clone();
        for line in [2., 1., 8., 3., 12., 1.] {
            shape = Shape::Rect {
                rect: rect_of(&shape),
                line,
            };
            shape = sharpened(&shape, 1.);
            assert_eq!((rect_of(&shape).w, rect_of(&shape).h), (50., 30.));
        }
        assert_eq!(shape, start);
    }

    #[test]
    fn only_rects_are_sharpened() {
        for object in [
            arrow_obj(p(1.2, 3.4), p(5.6, 7.8), 3.),
            text_obj(p(1.2, 3.4), "x", 20.),
        ] {
            assert_eq!(sharpened(&object.shape, 1.), object.shape);
        }
    }

    #[test]
    fn shift_is_found_only_between_otherwise_equal_objects() {
        let objects = [
            rect_obj(1., 2., 30., 40., 3.),
            arrow_obj(p(0.1, 0.2), p(50.3, 7.), 3.),
            text_obj(p(3., 4.), "hi", 20.),
        ];
        for object in &objects {
            let to = Object {
                shape: moved(&object.shape, 10.7, -3.1),
                ..object.clone()
            };
            let found = shift(object, &to).expect("nicht erkannt");
            assert_close(found.x, 10.7);
            assert_close(found.y, -3.1);
            let other = Object {
                color: Color::Blue,
                ..to
            };
            assert_eq!(shift(object, &other), None);
        }
        assert_eq!(shift(&objects[0], &objects[1]), None);
        assert_eq!(shift(&objects[0], &rect_obj(1., 2., 31., 40., 3.)), None);
        assert_eq!(shift(&objects[0], &rect_obj(1., 2., 30., 40., 5.)), None);
        assert_eq!(shift(&objects[2], &text_obj(p(3., 4.), "ho", 20.)), None);
        let bent = arrow_obj(p(0.1, 0.2), p(50.3, 8.), 3.);
        assert_eq!(shift(&objects[1], &bent), None);
    }

    // --- Zuschnitt ---

    fn c(x: u32, y: u32, w: u32, h: u32) -> PixelRect {
        PixelRect { x, y, w, h }
    }

    #[test]
    fn crop_drag_stays_inside_the_image() {
        let d = dragged_crop(
            c(50, 50, 100, 100),
            Handle::BottomRight,
            p(900., 900.),
            200,
            300,
        );
        assert_eq!(d, c(50, 50, 150, 250));
        let d = dragged_crop(
            c(50, 50, 100, 100),
            Handle::TopLeft,
            p(-30., -30.),
            200,
            300,
        );
        assert_eq!(d, c(0, 0, 150, 150));
    }

    #[test]
    fn crop_drag_keeps_the_minimum_size() {
        let d = dragged_crop(c(50, 50, 100, 100), Handle::Right, p(52., 0.), 200, 300);
        assert_eq!(d, c(50, 50, 10, 100));
        // Über die Gegenseite gezogen: Rahmen klappt um, Mindestgröße bleibt.
        let d = dragged_crop(c(50, 50, 100, 100), Handle::Left, p(300., 0.), 200, 300);
        assert_eq!(d, c(150, 50, 50, 100));
        let d = dragged_crop(c(50, 50, 100, 100), Handle::Left, p(152., 0.), 200, 300);
        assert_eq!(d, c(150, 50, 10, 100));
        let d = dragged_crop(c(50, 50, 100, 100), Handle::Left, p(148., 0.), 200, 300);
        assert_eq!(d, c(140, 50, 10, 100));
        let d = dragged_crop(c(50, 50, 100, 100), Handle::Top, p(0., -20.), 200, 300);
        assert_eq!(d, c(50, 0, 100, 150));
    }

    #[test]
    fn crop_of_a_tiny_original_is_the_whole_original() {
        let d = dragged_crop(c(0, 0, 6, 4), Handle::BottomRight, p(1., 1.), 6, 4);
        assert_eq!(d, c(0, 0, 6, 4));
        let d = dragged_crop(c(0, 0, 6, 4), Handle::TopLeft, p(5., 3.), 6, 4);
        assert_eq!(d, c(0, 0, 6, 4));
        assert_eq!(moved_crop(c(0, 0, 6, 4), 3., 3., 6, 4), c(0, 0, 6, 4));
    }

    #[test]
    fn crop_move_stays_inside() {
        assert_eq!(
            moved_crop(c(10, 10, 50, 50), 20., -5., 200, 100),
            c(30, 5, 50, 50)
        );
        assert_eq!(
            moved_crop(c(10, 10, 50, 50), 500., 500., 200, 100),
            c(150, 50, 50, 50)
        );
        assert_eq!(
            moved_crop(c(10, 10, 50, 50), -500., -500., 200, 100),
            c(0, 0, 50, 50)
        );
        assert_eq!(
            moved_crop(c(10, 10, 50, 50), 1e300, -1e300, 200, 100),
            c(150, 0, 50, 50)
        );
    }

    #[test]
    fn square_crop_grows_from_the_opposite_corner_and_stops_at_the_edge() {
        let square = |handle, to| square_crop(c(50, 60, 40, 20), handle, to, 200, 100);
        assert_eq!(square(Handle::BottomRight, p(75.6, 70.)), c(50, 60, 26, 26));
        assert_eq!(square(Handle::TopLeft, p(60., 50.)), c(60, 50, 30, 30));
        assert_eq!(square(Handle::BottomRight, p(40., 20.)), c(10, 20, 40, 40));
        assert_eq!(square(Handle::BottomRight, p(900., 70.)), c(50, 60, 40, 40));
        assert_eq!(square(Handle::TopRight, p(-900., 90.)), c(30, 80, 20, 20));
        assert_eq!(square(Handle::BottomRight, p(52., 61.)), c(50, 60, 10, 10));
        // Ein Seitengriff bewegt nur seine Seite.
        assert_eq!(square(Handle::Right, p(70., 0.)), c(50, 60, 20, 20));
    }

    /// Die feste Ecke liegt näher am Rand, als der Rahmen mindestens groß ist.
    #[test]
    fn square_crop_keeps_the_minimum_size_everywhere() {
        let start = c(195, 97, 0, 0);
        let d = square_crop(start, Handle::BottomRight, p(200., 100.), 200, 100);
        assert_eq!(d, c(190, 90, 10, 10));
        let d = square_crop(start, Handle::BottomRight, p(900., 900.), 200, 100);
        assert_eq!(d, c(190, 90, 10, 10));
        // Ein Quadrat hat hier keinen Platz, die Mindestgröße geht vor.
        let d = square_crop(c(0, 0, 5, 80), Handle::BottomRight, p(5., 60.), 5, 80);
        assert_eq!(d, c(0, 0, 5, 10));
    }

    #[test]
    fn crop_handles_degenerate_images() {
        let d = dragged_crop(c(0, 0, 0, 0), Handle::Right, p(5., 5.), 0, 0);
        assert_eq!(d, c(0, 0, 0, 0));
        let _ = moved_crop(c(0, 0, 0, 0), 5., 5., 0, 0);
        let _ = dragged_crop(c(0, 0, 10, 10), Handle::TopLeft, p(1e300, -1e300), 100, 100);
    }
}
