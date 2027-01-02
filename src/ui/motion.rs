//! Wo ein Bild liegt, das beim Kopieren oder Herausziehen fliegt. Rechnet nur, ohne
//! Fenster. Alle Zeiten, Maße und Kurven der Bewegung stehen hier.

use std::time::Duration;

use gpui::{Bounds, Pixels, Point, Size, point, px, size};
use gpui_component::animation::cubic_bezier;

const COPY: Duration = Duration::from_millis(520);
const COPY_OPEN: Duration = Duration::from_millis(560);
const LIFT: Duration = Duration::from_millis(260);
const HOME: Duration = Duration::from_millis(220);
/// Ein- und Ausblenden des Häkchens bei reduzierter Bewegung.
const CHECK_IN: f32 = 0.12;
const CHECK_OUT: f32 = 0.22;
const FADE: Duration = Duration::from_millis(120);
/// So lange steht das Häkchen, das Zeichnen am Anfang eingeschlossen.
pub(super) const CHECK: Duration = Duration::from_millis(1240);
pub(super) const CHECK_DRAWN: Duration = Duration::from_millis(200);

/// So weit löst sich der Abzug zuerst vom Bild.
const RISE: Pixels = px(8.);
/// Längere Seite des Bilds am Zeiger.
const AT_POINTER: f32 = 110.;
/// Längere Seite des Abzugs über dem offenen Bild im Editor.
const SHEET: f32 = 180.;
/// Längere Seiten bei der Ankunft im Symbol und im Knopf.
const IN_ICON: f32 = 18.;
const IN_BUTTON: f32 = 22.;
/// Abstand des Bilds vom Zeiger und der Bilder im Stapel.
const BESIDE_POINTER: f32 = 12.;
const STACK_OFFSET: f32 = 7.;
/// Abstand des Namensschilds vom untersten Bild.
const LABEL_GAP: f32 = 6.;
/// Anteil der Größe, mit dem ein Bild im Griff verschwindet.
const IN_GRIP: f32 = 0.2;
/// So viele Bilder zeigt ein Stapel höchstens.
pub(super) const STACK: usize = 3;
/// Deckkraft der Bilder im Raster, die gerade gezogen werden.
pub(super) const DRAGGED_OPACITY: f32 = 0.35;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Pose {
    pub bounds: Bounds<Pixels>,
    pub opacity: f32,
}

#[derive(Debug, Clone, Copy)]
enum Ease {
    /// Kommt schnell und bremst lange.
    Out,
    InOut,
}

impl Ease {
    fn apply(self, t: f32) -> f32 {
        match self {
            Ease::Out => cubic_bezier(0.16, 1., 0.3, 1.)(t),
            Ease::InOut => cubic_bezier(0.5, 0., 0.2, 1.)(t),
        }
    }
}

/// Der Weg eines Bilds. Zeitpunkte sind Anteile der Dauer, der erste ist 0.
#[derive(Debug, Clone)]
pub(super) struct Track {
    duration: Duration,
    start: Bounds<Pixels>,
    /// Bis wann welche Stelle mit welcher Kurve erreicht ist.
    moves: Vec<(f32, Bounds<Pixels>, Ease)>,
    /// Deckkraft zu den Zeitpunkten, dazwischen gleichmäßig.
    opacity: Vec<(f32, f32)>,
}

impl Track {
    fn new(
        duration: Duration,
        start: Bounds<Pixels>,
        moves: Vec<(f32, Bounds<Pixels>, Ease)>,
        opacity: Vec<(f32, f32)>,
    ) -> Track {
        Track {
            duration,
            start,
            moves,
            opacity,
        }
    }

    /// Ein Abzug löst sich vom Bild in der Library und fliegt ins Kopiersymbol.
    pub fn copy_from_tile(from: Bounds<Pixels>, target: Point<Pixels>) -> Track {
        let icon = Bounds::centered_at(target, fit(from.size, IN_ICON));
        let lifted = from + point(RISE, -RISE);
        Track::new(
            COPY,
            from,
            vec![(0.28, lifted, Ease::Out), (0.94, icon, Ease::InOut)],
            vec![(0., 1.), (0.94, 1.), (1., 0.)],
        )
    }

    /// Ein Abzug erscheint über dem offenen Bild und fliegt in den Knopf.
    pub fn copy_over_picture(
        center: Point<Pixels>,
        picture: Size<Pixels>,
        target: Point<Pixels>,
    ) -> Track {
        let sheet = Bounds::centered_at(center, fit(picture, SHEET));
        let below = Bounds::centered_at(
            center + point(px(0.), RISE),
            sheet.size.map(|side| side * 0.9),
        );
        let button = Bounds::centered_at(target, fit(picture, IN_BUTTON));
        Track::new(
            COPY_OPEN,
            below,
            vec![(0.32, sheet, Ease::Out), (0.94, button, Ease::InOut)],
            vec![(0., 0.), (0.32, 1.), (0.94, 1.), (1., 0.)],
        )
    }

    /// Ein Bild hebt sich von seinem Platz ab.
    pub fn lift(from: Bounds<Pixels>, rest: Bounds<Pixels>) -> Track {
        Track::new(LIFT, from, vec![(1., rest, Ease::Out)], vec![(0., 1.)])
    }

    /// Ein Bild wächst aus dem Griff des Editors.
    pub fn grow(grip: Point<Pixels>, rest: Bounds<Pixels>) -> Track {
        Track::new(
            LIFT,
            in_grip(grip, rest),
            vec![(1., rest, Ease::Out)],
            vec![(0., 0.), (0.3, 1.)],
        )
    }

    pub fn home(from: Bounds<Pixels>, to: Bounds<Pixels>) -> Track {
        Track::new(HOME, from, vec![(1., to, Ease::Out)], vec![(0., 1.)])
    }

    pub fn into_grip(from: Bounds<Pixels>, grip: Point<Pixels>) -> Track {
        Track::new(
            HOME,
            from,
            vec![(1., in_grip(grip, from), Ease::Out)],
            vec![(0., 1.), (0.7, 1.), (1., 0.)],
        )
    }

    pub fn fade_out(from: Pose) -> Track {
        Track::new(
            FADE,
            from.bounds,
            Vec::new(),
            vec![(0., from.opacity), (1., 0.)],
        )
    }

    pub fn duration(&self) -> Duration {
        self.duration
    }

    /// Nach dem Ende die letzte Pose.
    pub fn pose(&self, elapsed: Duration) -> Pose {
        let now = (elapsed.as_secs_f32() / self.duration.as_secs_f32()).min(1.);
        Pose {
            bounds: self.bounds_at(now),
            opacity: self.opacity_at(now),
        }
    }

    fn bounds_at(&self, now: f32) -> Bounds<Pixels> {
        let (mut since, mut from) = (0., self.start);
        for &(until, to, ease) in &self.moves {
            if now < until {
                return between(from, to, ease.apply((now - since) / (until - since)));
            }
            (since, from) = (until, to);
        }
        from
    }

    fn opacity_at(&self, now: f32) -> f32 {
        let (mut since, mut from) = (0., 1.);
        for &(until, to) in &self.opacity {
            if now < until {
                return from + (to - from) * (now - since) / (until - since);
            }
            (since, from) = (until, to);
        }
        from
    }
}

/// Deckkraft des Häkchens bei reduzierter Bewegung.
pub(super) fn check_opacity(elapsed: Duration) -> f32 {
    let (now, end) = (elapsed.as_secs_f32(), CHECK.as_secs_f32());
    (now / CHECK_IN).min((end - now) / CHECK_OUT).clamp(0., 1.)
}

fn between(from: Bounds<Pixels>, to: Bounds<Pixels>, t: f32) -> Bounds<Pixels> {
    let mix = |from: Pixels, to: Pixels| from + (to - from) * t;
    Bounds {
        origin: point(
            mix(from.origin.x, to.origin.x),
            mix(from.origin.y, to.origin.y),
        ),
        size: size(
            mix(from.size.width, to.size.width),
            mix(from.size.height, to.size.height),
        ),
    }
}

fn in_grip(grip: Point<Pixels>, picture: Bounds<Pixels>) -> Bounds<Pixels> {
    Bounds::centered_at(grip, picture.size.map(|side| side * IN_GRIP))
}

/// Gleiches Seitenverhältnis, längere Seite `side`.
pub(super) fn fit(picture: Size<Pixels>, side: f32) -> Size<Pixels> {
    let longer = picture.width.max(picture.height).max(px(1.));
    picture.map(|length| px(side) * (length / longer))
}

/// Wo das Bild `index` eines Stapels neben dem Zeiger ruht, von ihm aus gemessen.
pub(super) fn rest(picture: Size<Pixels>, index: usize) -> Bounds<Pixels> {
    let offset = px(BESIDE_POINTER + STACK_OFFSET * index as f32);
    Bounds {
        origin: point(offset, offset),
        size: fit(picture, AT_POINTER),
    }
}

/// Wo das Namensschild unter den ruhenden Bildern steht, vom Zeiger aus gemessen.
pub(super) fn label(rests: impl Iterator<Item = Bounds<Pixels>>) -> Point<Pixels> {
    let below = rests.map(|rest| rest.bottom() + px(LABEL_GAP));
    point(
        px(BESIDE_POINTER),
        below.fold(px(BESIDE_POINTER), |lowest, below| lowest.max(below)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::bounds;

    const TARGET: Point<Pixels> = Point {
        x: px(300.),
        y: px(600.),
    };

    fn tile() -> Bounds<Pixels> {
        bounds(point(px(40.), px(80.)), size(px(160.), px(100.)))
    }

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[track_caller]
    fn assert_near(actual: Bounds<Pixels>, expected: Bounds<Pixels>) {
        let all = |b: Bounds<Pixels>| {
            [b.origin.x, b.origin.y, b.size.width, b.size.height].map(f32::from)
        };
        let near = all(actual)
            .iter()
            .zip(all(expected))
            .all(|(a, b)| (a - b).abs() < 0.05);
        assert!(near, "{actual:?} statt {expected:?}");
    }

    fn all() -> [Track; 7] {
        let rest = rest(tile().size, 0);
        [
            Track::copy_from_tile(tile(), TARGET),
            Track::copy_over_picture(point(px(400.), px(300.)), tile().size, TARGET),
            Track::lift(tile(), rest),
            Track::grow(TARGET, rest),
            Track::home(rest, tile()),
            Track::into_grip(rest, TARGET),
            Track::fade_out(Pose {
                bounds: tile(),
                opacity: 1.,
            }),
        ]
    }

    #[test]
    fn a_copy_starts_on_the_tile_and_ends_on_the_icon() {
        let track = Track::copy_from_tile(tile(), TARGET);
        let start = track.pose(ms(0));
        assert_near(start.bounds, tile());
        assert_eq!(start.opacity, 1.);

        let lifted = track.pose(Duration::from_secs_f32(0.52 * 0.28));
        assert_near(lifted.bounds, tile() + point(px(8.), px(-8.)));

        let end = track.pose(ms(520));
        let small = size(px(18.), px(11.25));
        assert_near(end.bounds, Bounds::centered_at(TARGET, small));
        assert_eq!(end.opacity, 0.);
    }

    #[test]
    fn a_copy_of_the_open_picture_appears_over_its_middle() {
        let center = point(px(400.), px(300.));
        let track = Track::copy_over_picture(center, size(px(1200.), px(750.)), TARGET);
        assert_eq!(track.pose(ms(0)).opacity, 0.);
        let shown = track.pose(Duration::from_secs_f32(0.56 * 0.32));
        let sheet = size(px(180.), px(112.5));
        assert_near(shown.bounds, Bounds::centered_at(center, sheet));
        assert!(shown.opacity > 0.99);
        let end = track.pose(ms(560));
        assert_near(
            end.bounds,
            Bounds::centered_at(TARGET, size(px(22.), px(13.75))),
        );
    }

    #[test]
    fn a_picture_grows_out_of_the_grip_and_back_into_it() {
        let rest = rest(size(px(1200.), px(750.)), 0);
        let in_grip = Bounds::centered_at(TARGET, size(px(22.), px(13.75)));
        let grow = Track::grow(TARGET, rest);
        assert_near(grow.pose(ms(0)).bounds, in_grip);
        assert_eq!(grow.pose(ms(0)).opacity, 0.);
        assert_near(grow.pose(ms(260)).bounds, rest);
        assert_eq!(grow.pose(ms(260)).opacity, 1.);
        let back = Track::into_grip(rest, TARGET);
        assert_near(back.pose(ms(0)).bounds, rest);
        assert_eq!(back.pose(ms(110)).opacity, 1.);
        assert_near(back.pose(ms(220)).bounds, in_grip);
        assert_eq!(back.pose(ms(220)).opacity, 0.);
    }

    #[test]
    fn lifting_and_flying_home_join_two_places() {
        let rest = rest(tile().size, 1);
        for (track, from, to) in [
            (Track::lift(tile(), rest), tile(), rest),
            (Track::home(rest, tile()), rest, tile()),
        ] {
            assert_near(track.pose(ms(0)).bounds, from);
            assert_near(track.pose(track.duration()).bounds, to);
            assert_eq!(track.pose(track.duration() / 2).opacity, 1.);
        }
    }

    #[test]
    fn pictures_keep_their_shape() {
        assert_eq!(
            fit(size(px(1200.), px(750.)), 110.),
            size(px(110.), px(68.75))
        );
        assert_eq!(fit(size(px(420.), px(900.)), 110.).height, px(110.));
        for (index, track) in all().iter().enumerate() {
            for step in 0..=10 {
                let size = track.pose(track.duration() * step / 10).bounds.size;
                let ratio = size.width / size.height;
                assert!((ratio - 1.6).abs() < 0.01, "{index}, {step}: {ratio}");
            }
        }
    }

    #[test]
    fn tracks_last_as_long_as_specified() {
        let durations = all().map(|track| track.duration().as_millis());
        assert_eq!(durations, [520, 560, 260, 260, 220, 220, 120]);
    }

    #[test]
    fn after_the_end_the_last_pose_stays() {
        for track in all() {
            let (end, later) = (
                track.pose(track.duration()),
                track.pose(track.duration() * 10),
            );
            assert_eq!((end.bounds, end.opacity), (later.bounds, later.opacity));
        }
    }

    #[test]
    fn the_check_fades_in_and_out() {
        for (at, expected) in [(0, 0.), (60, 0.5), (120, 1.), (1020, 1.), (1130, 0.5)] {
            let opacity = check_opacity(ms(at));
            assert!((opacity - expected).abs() < 0.01, "{at}: {opacity}");
        }
        assert_eq!(check_opacity(CHECK), 0.);
        assert_eq!(check_opacity(CHECK * 2), 0.);
    }

    #[test]
    fn stacked_pictures_are_offset() {
        let picture = size(px(1200.), px(750.));
        assert_eq!(rest(picture, 0).origin, point(px(12.), px(12.)));
        assert_eq!(rest(picture, 2).origin, point(px(26.), px(26.)));
        assert_eq!(rest(picture, 2).size, size(px(110.), px(68.75)));
    }
}
