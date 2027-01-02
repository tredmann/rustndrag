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
/// Bis ein gelöschtes Bild ganz zerfallen ist. Einzelne Stücke sind um bis zu
/// `SHATTER_SPREAD` früher weg.
pub(super) const SHATTER: Duration = Duration::from_millis(450);
const SHATTER_SPREAD: f32 = 0.12;
/// Abstand zwischen mehreren Bildern, zusammen höchstens `SHATTER_STAGGER`.
const SHATTER_STEP: Duration = Duration::from_millis(40);
const SHATTER_STAGGER: Duration = Duration::from_millis(160);
/// So lange warten die übrigen Kacheln, bevor sie in die Lücke gleiten.
const GLIDE_WAIT: Duration = Duration::from_millis(60);
/// Das ganze Nachrücken, samt Warten.
pub(super) const GLIDE: Duration = Duration::from_millis(280);
const FADE: Duration = Duration::from_millis(120);
/// So lange verblasst die Kachel einer gelöschten Aufnahme.
pub(super) const TILE_FADE: Duration = FADE;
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

/// So viele Stücke liegen in einem Bild höchstens nebeneinander.
const SHARD_COLUMNS: f32 = 12.;
/// So viele Stücke gibt es bei einem Löschen höchstens, sonst ruckelt es.
const MAX_SHARDS: usize = 480;
const SHARD_END_SIZE: f32 = 0.5;
/// Ab diesem Anteil des Wegs blendet ein Stück aus.
const SHARD_SOLID: f32 = 0.35;
/// So weit treiben die Stücke je nach ihrer Lage im Bild auseinander, von Rand zu Rand.
const SPREAD_X: f32 = 90.;
const SPREAD_Y: f32 = 70.;
/// So weit sinken sie, und so weit streut jedes für sich.
const SINK: f32 = 24.;
const SCATTER: f32 = 50.;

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
    /// Bremst gleichmäßiger als `Out`.
    Drift,
}

impl Ease {
    fn apply(self, t: f32) -> f32 {
        match self {
            Ease::Out => cubic_bezier(0.16, 1., 0.3, 1.)(t),
            Ease::InOut => cubic_bezier(0.5, 0., 0.2, 1.)(t),
            Ease::Drift => cubic_bezier(0.3, 0.6, 0.6, 1.)(t),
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

/// Ein Stück eines gelöschten Bilds.
#[derive(Debug, Clone)]
pub(super) struct Shard {
    /// Wo das Bild liegt.
    origin: Point<Pixels>,
    part: Bounds<Pixels>,
    drift: Point<Pixels>,
    duration: Duration,
}

impl Shard {
    /// Der Ausschnitt des Bilds, ab dessen linker oberer Ecke.
    pub fn part(&self) -> Bounds<Pixels> {
        self.part
    }

    /// Wo das Stück liegt, in denselben Koordinaten wie das Bild.
    pub fn pose(&self, elapsed: Duration) -> Pose {
        let time = (elapsed.as_secs_f32() / self.duration.as_secs_f32()).min(1.);
        // Die Kurve trifft ihr Ende nur ungefähr.
        let way = if time < 1. {
            Ease::Drift.apply(time)
        } else {
            1.
        };
        let center = self.origin + self.part.center() + self.drift * way;
        let scale = 1. + (SHARD_END_SIZE - 1.) * way;
        let bounds = Bounds::centered_at(center, self.part.size.map(|side| side * scale));
        let opacity = ((1. - way) / (1. - SHARD_SOLID)).clamp(0., 1.);
        Pose { bounds, opacity }
    }
}

/// Zerlegt ein Bild in etwa quadratische Stücke. `pictures` zerfallen zusammen, `seed`
/// unterscheidet sie.
pub(super) fn shatter(picture: Bounds<Pixels>, pictures: usize, seed: usize) -> Vec<Shard> {
    let (width, height) = (
        f32::from(picture.size.width),
        f32::from(picture.size.height),
    );
    if width <= 0. || height <= 0. {
        return Vec::new();
    }
    let most = (MAX_SHARDS / pictures.max(1)).max(2);
    let columns = (most as f32 * width / height).sqrt().floor();
    let columns = columns.clamp(2., SHARD_COLUMNS);
    let rows = (columns * height / width).round();
    let rows = rows.clamp(1., (most as f32 / columns).floor().max(1.));
    let part = size(px(width / columns), px(height / rows));
    let (columns, rows) = (columns as usize, rows as usize);
    let shard = |column: usize, row: usize| {
        let random = |which| scattered([seed, column, row, which]);
        // Von -0,5 am linken oder oberen Rand bis 0,5 am anderen.
        let side = |index: usize, count: usize| (index as f32 + 0.5) / count as f32 - 0.5;
        let drift = point(
            px(side(column, columns) * SPREAD_X + (random(0) - 0.5) * SCATTER),
            px(side(row, rows) * SPREAD_Y + (random(1) - 0.5) * SCATTER + SINK),
        );
        Shard {
            origin: picture.origin,
            part: Bounds {
                origin: point(part.width * column as f32, part.height * row as f32),
                size: part,
            },
            drift,
            duration: SHATTER - Duration::from_secs_f32(random(2) * SHATTER_SPREAD),
        }
    };
    (0..rows)
        .flat_map(|row| (0..columns).map(move |column| (column, row)))
        .map(|(column, row)| shard(column, row))
        .collect()
}

/// Ein unregelmäßiger Wert von 0 bis 1, zu denselben Zahlen immer derselbe.
fn scattered(numbers: [usize; 4]) -> f32 {
    let mut mixed: u32 = 0x9e37_79b9;
    for number in numbers {
        mixed = (mixed ^ number as u32).wrapping_mul(0x85eb_ca6b);
        mixed ^= mixed >> 13;
        mixed = mixed.wrapping_mul(0xc2b2_ae35);
        mixed ^= mixed >> 16;
    }
    (mixed >> 16) as f32 / 65536.
}

/// So viel später beginnt das Bild `index`, wenn mehrere zusammen zerfallen.
pub(super) fn shatter_delay(index: usize, pictures: usize) -> Duration {
    let step = SHATTER_STEP.min(SHATTER_STAGGER / pictures.max(1) as u32);
    step * index as u32
}

/// Deckkraft der Kachel, aus der ein Bild gelöscht ist.
pub(super) fn tile_opacity(elapsed: Duration) -> f32 {
    (1. - elapsed.as_secs_f32() / TILE_FADE.as_secs_f32()).max(0.)
}

/// Anteil des Wegs in die Lücke, der einer Kachel noch fehlt.
pub(super) fn glide_left(elapsed: Duration) -> f32 {
    if elapsed >= GLIDE {
        return 0.;
    }
    let gliding = elapsed.saturating_sub(GLIDE_WAIT).as_secs_f32();
    if gliding == 0. {
        return 1.;
    }
    1. - Ease::Out.apply(gliding / (GLIDE - GLIDE_WAIT).as_secs_f32())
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

    fn picture() -> Bounds<Pixels> {
        bounds(point(px(30.), px(50.)), size(px(148.), px(100.)))
    }

    fn mean(values: impl Iterator<Item = f32>) -> f32 {
        let all: Vec<f32> = values.collect();
        all.iter().sum::<f32>() / all.len() as f32
    }

    #[test]
    fn shards_cover_the_picture() {
        let shards = shatter(picture(), 1, 0);
        assert_eq!(shards.len(), 12 * 8);
        let area = |b: Bounds<Pixels>| f32::from(b.size.width) * f32::from(b.size.height);
        let covered: f32 = shards.iter().map(|shard| area(shard.part())).sum();
        assert!((covered - 14800.).abs() < 1., "{covered}");
        for (index, shard) in shards.iter().enumerate() {
            let pose = shard.pose(ms(0));
            assert_near(pose.bounds, shard.part() + picture().origin);
            assert_eq!(pose.opacity, 1.);
            for other in &shards[index + 1..] {
                let shared = shard.part().intersect(&other.part()).size;
                assert!(shared.width < px(0.01) || shared.height < px(0.01));
            }
        }
    }

    #[test]
    fn shards_end_half_as_big_and_invisible() {
        for shard in shatter(picture(), 1, 3) {
            let end = shard.pose(SHATTER);
            assert_eq!(end.opacity, 0.);
            let half = shard.part().size.map(|side| side * 0.5);
            assert!((end.bounds.size.width - half.width).abs() < px(0.01));
            assert!((end.bounds.size.height - half.height).abs() < px(0.01));
            assert!(shard.pose(ms(329)).opacity > 0.);
        }
    }

    #[test]
    fn shards_drift_apart_and_down() {
        let shards = shatter(picture(), 1, 0);
        let moved =
            |shard: &Shard| shard.pose(SHATTER).bounds.center() - shard.pose(ms(0)).bounds.center();
        let down = mean(shards.iter().map(|shard| f32::from(moved(shard).y)));
        assert!((down - 24.).abs() < 10., "{down}");
        let side = |left: bool| {
            let part = |shard: &&Shard| (shard.part().left() < px(1.)) == left;
            let edge =
                |shard: &&Shard| shard.part().left() < px(1.) || shard.part().right() > px(147.);
            let side = shards.iter().filter(edge).filter(part);
            mean(side.map(|shard| f32::from(moved(shard).x)))
        };
        assert!(side(true) < -20., "{}", side(true));
        assert!(side(false) > 20., "{}", side(false));
    }

    #[test]
    fn many_pictures_make_coarser_shards() {
        let counts = [1, 5, 24, 200].map(|pictures| shatter(picture(), pictures, 0).len());
        assert!(counts.is_sorted_by(|a, b| a >= b), "{counts:?}");
        assert!(counts[2] * 24 <= 480, "{counts:?}");
        for (width, height) in [(2., 300.), (300., 2.), (148., 100.)] {
            let narrow = bounds(Point::default(), size(px(width), px(height)));
            for pictures in [1, 200] {
                let shards = shatter(narrow, pictures, 0);
                assert!((2..=480).contains(&shards.len()), "{}", shards.len());
                let end = shards[0].pose(ms(200));
                assert!(f32::from(end.bounds.center().x + end.bounds.center().y).is_finite());
            }
        }
        assert!(shatter(Bounds::default(), 1, 0).is_empty());
    }

    #[test]
    fn later_pictures_wait_at_most_160_ms() {
        assert_eq!(shatter_delay(0, 2), ms(0));
        assert_eq!(shatter_delay(1, 2), ms(40));
        assert!(shatter_delay(23, 24) > ms(140));
        assert!(shatter_delay(23, 24) < ms(160));
    }

    #[test]
    fn shards_are_the_same_every_time() {
        let poses = |seed| -> Vec<Pose> {
            let shards = shatter(picture(), 1, seed);
            shards.iter().map(|shard| shard.pose(ms(200))).collect()
        };
        assert_eq!(poses(1), poses(1));
        assert_ne!(poses(1), poses(2));
    }

    #[test]
    fn tiles_wait_and_then_glide() {
        assert_eq!([0, 60].map(|at| glide_left(ms(at))), [1., 1.]);
        let on_the_way = [70, 100, 150, 220].map(|at| glide_left(ms(at)));
        assert!(on_the_way.is_sorted_by(|a, b| a > b), "{on_the_way:?}");
        assert!(on_the_way[0] < 1. && on_the_way[3] > 0.);
        assert_eq!(glide_left(GLIDE), 0.);
        assert_eq!(GLIDE, ms(280));
    }

    #[test]
    fn a_deleted_tile_fades() {
        let opacity = [0, 60, 120, 500].map(|at| tile_opacity(ms(at)));
        assert_eq!(opacity[0], 1.);
        assert!((opacity[1] - 0.5).abs() < 0.01);
        assert_eq!(opacity[2..], [0., 0.]);
    }
}
