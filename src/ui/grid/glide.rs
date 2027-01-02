//! Wie die übrigen Kacheln nach dem Löschen in die Lücke gleiten. Rechnet nur, das
//! Raster verschiebt sie beim Zeichnen.

use std::collections::HashMap;
use std::ops::Range;
use std::time::Instant;

use gpui::{Pixels, Point, point, px};

use crate::ui::motion;

pub(super) struct Glide {
    /// Alte Stellen der gelöschten Aufnahmen, aufsteigend.
    removed: Vec<usize>,
    /// Wie weit Kacheln eines unterbrochenen Gleitens noch verschoben waren.
    carried: HashMap<String, Point<Pixels>>,
    /// Die Anzeige nach dem Löschen. Ändert sie sich, gilt das Gleiten nicht mehr.
    order: Vec<String>,
    started: Instant,
    scrolled_before: Pixels,
    /// Scrollposition danach. Fest steht sie erst nach dem ersten Zeichnen.
    scrolled_after: Option<Pixels>,
    drawn: bool,
    /// Zu viele Kacheln kämen von außerhalb. Dann gleitet keine, sonst wäre das
    /// Fenster erst einmal leer.
    too_far: bool,
}

impl Glide {
    pub fn new(
        removed: Vec<usize>,
        carried: HashMap<String, Point<Pixels>>,
        order: Vec<String>,
        scrolled: Pixels,
        started: Instant,
    ) -> Glide {
        Glide {
            removed,
            carried,
            order,
            started,
            scrolled_before: scrolled,
            scrolled_after: None,
            drawn: false,
            too_far: false,
        }
    }

    /// Vor jedem Zeichnen. Ab dem zweiten Mal gilt die gemessene Scrollposition.
    pub fn begin_frame(&mut self) {
        self.drawn = self.scrolled_after.is_some();
    }

    /// Die Liste begrenzt die Scrollposition erst beim Zeichnen und fragt vorher schon
    /// einmal zum Messen. Deshalb gilt im ersten Bild die letzte Meldung.
    ///
    /// `columns` Kacheln, also eine Zeile, müssen schon vorher zu sehen gewesen sein.
    /// `rows` sind die gezeichneten Stellen, `is_visible` beurteilt einen Platz im
    /// ungescrollten Raster.
    pub fn scrolled(
        &mut self,
        scrolled: Pixels,
        columns: usize,
        rows: Range<usize>,
        place: impl Fn(usize) -> Point<Pixels>,
        is_visible: impl Fn(Point<Pixels>) -> bool,
    ) {
        if self.drawn {
            return;
        }
        self.scrolled_after = Some(scrolled);
        self.too_far = false;
        let visible = rows.filter(|&position| is_visible(place(position)));
        let (mut all, mut seen) = (0, 0);
        for position in visible {
            let Some(id) = self.order.get(position) else {
                break;
            };
            let start = place(position) + self.offset(id, position, &place, self.started);
            all += 1;
            seen += usize::from(is_visible(start));
        }
        self.too_far = seen < columns.min(all);
    }

    pub fn is_for<'a>(&self, order: impl Iterator<Item = &'a str>) -> bool {
        order.eq(self.order.iter().map(String::as_str))
    }

    /// So weit liegt die Kachel an der neuen Stelle `position` jetzt neben ihrem Platz.
    /// `place` gibt den Platz einer Stelle im ungescrollten Raster.
    pub fn offset(
        &self,
        id: &str,
        position: usize,
        place: impl Fn(usize) -> Point<Pixels>,
        now: Instant,
    ) -> Point<Pixels> {
        let left = motion::glide_left(now - self.started);
        if left == 0. || self.too_far {
            return Point::default();
        }
        let moved = self
            .scrolled_after
            .map_or(px(0.), |after| self.scrolled_before - after);
        let carried = self.carried.get(id).copied().unwrap_or_default();
        let start = place(self.old_position(position)) - place(position);
        (start + point(px(0.), moved) + carried) * left
    }

    fn old_position(&self, position: usize) -> usize {
        // Jede gelöschte Stelle davor schiebt die alte um eins nach hinten.
        self.removed.iter().fold(position, |position, &removed| {
            position + usize::from(removed <= position)
        })
    }

    /// Alle Kacheln, die jetzt neben ihrem Platz liegen.
    pub fn offsets(
        &self,
        place: impl Fn(usize) -> Point<Pixels>,
        now: Instant,
    ) -> HashMap<String, Point<Pixels>> {
        let all = self.order.iter().enumerate();
        all.map(|(position, id)| (id.clone(), self.offset(id, position, &place, now)))
            .filter(|(_, offset)| *offset != Point::default())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn place(position: usize) -> Point<Pixels> {
        point(
            px((position % 4) as f32 * 10.),
            px((position / 4) as f32 * 100.),
        )
    }

    fn glide(removed: &[usize], carried: &[(&str, Point<Pixels>)]) -> Glide {
        let carried = carried.iter().map(|(id, by)| (id.to_string(), *by));
        let order = ["a", "b", "c"].map(String::from).into();
        Glide::new(
            removed.into(),
            carried.collect(),
            order,
            px(-50.),
            Instant::now(),
        )
    }

    #[test]
    fn the_old_place_follows_from_the_removed_positions() {
        let glide = glide(&[1, 3], &[]);
        let offset = |position| glide.offset("a", position, place, glide.started);
        assert_eq!(offset(0), Point::default());
        assert_eq!(offset(1), point(px(10.), px(0.)));
        // Von Stelle 4, dem Anfang der zweiten Zeile.
        assert_eq!(offset(2), point(px(-20.), px(100.)));
    }

    #[test]
    fn scrolling_and_an_earlier_glide_add_up() {
        let mut glide = glide(&[5], &[("b", point(px(3.), px(4.)))]);
        glide.begin_frame();
        let scrolled = |glide: &mut Glide, to| glide.scrolled(px(to), 4, 0..3, place, |_| true);
        scrolled(&mut glide, -50.);
        scrolled(&mut glide, -20.);
        glide.begin_frame();
        // Späteres Scrollen nimmt die Kacheln einfach mit.
        scrolled(&mut glide, -10.);
        let now = glide.started;
        assert_eq!(glide.offset("a", 0, place, now), point(px(0.), px(-30.)));
        assert_eq!(glide.offset("b", 1, place, now), point(px(3.), px(-26.)));
        let offsets = glide.offsets(place, now + Duration::from_secs(1));
        assert!(offsets.is_empty());
    }
}
