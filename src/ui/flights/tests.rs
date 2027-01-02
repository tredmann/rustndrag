//! Fliegende Bilder in einem eigenen kleinen Testfenster. Die Uhr stellt der Test.

use std::sync::Weak;
use std::time::Duration;

use gpui::{Entity, TestAppContext, VisualTestContext, bounds, point, size};
use image::RgbaImage;

use super::*;
use crate::ui::thumb_cache::to_render;

struct Stage {
    flights: Entity<Flights>,
    shows_target: bool,
    renders: Rc<Cell<usize>>,
}

impl Render for Stage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renders.set(self.renders.get() + 1);
        let flights = self.flights.read(cx);
        flights.target().set(None);
        let sign = copy_sign(flights.mark(), cx);
        let target = self.shows_target.then(|| {
            div()
                .absolute()
                .left(px(300.))
                .top(px(500.))
                .size(px(32.))
                .child(record(flights.target()))
                .child(sign)
        });
        div()
            .size_full()
            .children(target)
            .child(self.flights.clone())
    }
}

struct Show {
    stage: Entity<Stage>,
    flights: Entity<Flights>,
    renders: Rc<Cell<usize>>,
}

fn show(cx: &mut TestAppContext) -> (Show, &mut VisualTestContext) {
    cx.update(theme::init);
    let renders = Rc::new(Cell::new(0));
    let counter = renders.clone();
    let (stage, cx) = cx.add_window_view(|_, cx| {
        let flights = cx.new(Flights::new);
        cx.observe(&flights, |_, _, cx| cx.notify()).detach();
        Stage {
            flights,
            shows_target: true,
            renders: counter,
        }
    });
    cx.run_until_parked();
    let flights = stage.read_with(cx, |stage, _| stage.flights.clone());
    let show = Show {
        stage,
        flights,
        renders,
    };
    (show, cx)
}

fn picture() -> Arc<RenderImage> {
    to_render(RgbaImage::new(160, 100))
}

fn tile() -> CopyFrom {
    CopyFrom::Tile(bounds(point(px(40.), px(80.)), size(px(160.), px(100.))))
}

impl Show {
    fn copy(&self, image: Arc<RenderImage>, cx: &mut VisualTestContext) {
        self.flights.update(cx, |flights, cx| {
            flights.copied("a", Some((image, tile())), cx)
        });
        cx.run_until_parked();
    }

    fn mark(&self, cx: &VisualTestContext) -> Option<u64> {
        self.flights
            .read_with(cx, |flights, _| flights.mark().map(|mark| mark.number))
    }
}

/// Lässt Zeit vergehen und zeichnet neu.
fn wait(ms: u64, cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

fn flies(cx: &mut VisualTestContext) -> bool {
    cx.debug_bounds("flight-0").is_some()
}

#[gpui::test]
fn the_check_appears_when_the_picture_arrives(cx: &mut TestAppContext) {
    let (show, cx) = show(cx);
    show.copy(picture(), cx);
    let start = cx.debug_bounds("flight-0").expect("flight-0");
    assert_eq!(start.origin, point(px(40.), px(80.)));
    wait(260, cx);
    assert!(flies(cx));
    assert_eq!(show.mark(cx), None);
    assert!(cx.debug_bounds("copy-check").is_none());
    wait(260, cx);
    assert!(!flies(cx));
    assert!(show.mark(cx).is_some());
    assert!(cx.debug_bounds("copy-check").is_some());
    wait(1239, cx);
    assert!(show.mark(cx).is_some());
    wait(1, cx);
    assert_eq!(show.mark(cx), None);
    assert!(cx.debug_bounds("copy-check").is_none());
}

#[gpui::test]
fn copying_again_restarts_the_flight(cx: &mut TestAppContext) {
    let (show, cx) = show(cx);
    for _ in 0..3 {
        show.copy(picture(), cx);
        assert!(flies(cx));
        assert!(cx.debug_bounds("flight-1").is_none());
        wait(100, cx);
    }
    wait(419, cx);
    assert_eq!(show.mark(cx), None);
    wait(1, cx);
    let first = show.mark(cx).expect("Häkchen");

    show.copy(picture(), cx);
    assert_eq!(show.mark(cx), None);
    wait(520, cx);
    assert!(show.mark(cx).expect("Häkchen") > first);
    // Das alte Häkchen hätte hier geendet.
    wait(800, cx);
    assert!(show.mark(cx).is_some());
}

#[gpui::test]
fn without_picture_or_motion_only_the_check_appears(cx: &mut TestAppContext) {
    let (show, cx) = show(cx);
    show.flights
        .update(cx, |flights, cx| flights.copied("a", None, cx));
    assert!(show.mark(cx).is_some());
    wait(1240, cx);
    assert_eq!(show.mark(cx), None);

    cx.update(|_, cx| cx.set_reduce_motion(true));
    show.copy(picture(), cx);
    assert!(!flies(cx));
    assert!(show.mark(cx).is_some());
    wait(1240, cx);
    assert_eq!(show.mark(cx), None);

    let track = Track::home(tile_bounds(), tile_bounds());
    show.flights.update(cx, |flights, cx| {
        flights.send_home(vec![(picture(), track)], cx)
    });
    cx.run_until_parked();
    assert!(!flies(cx));
}

fn tile_bounds() -> Bounds<Pixels> {
    bounds(point(px(40.), px(80.)), size(px(160.), px(100.)))
}

#[gpui::test]
fn pictures_flying_home_leave_no_check(cx: &mut TestAppContext) {
    let (show, cx) = show(cx);
    let sheets = (0..2)
        .map(|_| (picture(), Track::home(tile_bounds(), tile_bounds())))
        .collect();
    show.flights
        .update(cx, |flights, cx| flights.send_home(sheets, cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds("flight-1").is_some());
    wait(220, cx);
    assert!(!flies(cx));
    assert_eq!(show.mark(cx), None);
}

#[gpui::test]
fn a_flight_fades_when_its_target_is_gone(cx: &mut TestAppContext) {
    let (show, cx) = show(cx);
    show.copy(picture(), cx);
    wait(200, cx);
    show.stage.update(cx, |stage, cx| {
        stage.shows_target = false;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(flies(cx));
    wait(120, cx);
    assert!(!flies(cx));
    wait(400, cx);
    assert_eq!(show.mark(cx), None);
}

#[gpui::test]
fn nothing_is_drawn_after_the_end(cx: &mut TestAppContext) {
    let (show, cx) = show(cx);
    show.copy(picture(), cx);
    wait(520, cx);
    wait(1240, cx);
    let before = show.renders.get();
    for _ in 0..10 {
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
    }
    assert_eq!(show.renders.get(), before);
}

#[gpui::test]
fn pictures_are_released_at_the_end_and_with_the_window(cx: &mut TestAppContext) {
    let (show, cx) = show(cx);
    let start = |cx: &mut VisualTestContext| -> Weak<RenderImage> {
        let image = picture();
        let weak = Arc::downgrade(&image);
        show.copy(image, cx);
        weak
    };
    let replaced = start(cx);
    wait(100, cx);
    let ended = start(cx);
    wait(1, cx);
    assert!(replaced.upgrade().is_none(), "ersetzt");
    assert!(ended.upgrade().is_some());
    wait(520, cx);
    assert!(ended.upgrade().is_none(), "angekommen");

    let closed = start(cx);
    wait(100, cx);
    drop(show);
    cx.update(|window, _| window.remove_window());
    cx.run_until_parked();
    assert!(closed.upgrade().is_none(), "Fenster zu");
}
