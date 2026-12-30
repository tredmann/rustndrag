//! Ein Overlay-Fenster: Standbild, Abdunkeln, Fadenkreuz und Maße. Eingaben
//! gehen in den gemeinsamen `SelectionState`, Ergebnisse an die `Session`.
//! Das Fenster schließt sich nie selbst.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, Bounds, Context, Corners, DispatchPhase, Entity, Hsla, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, RenderImage, Window,
    black, canvas, div, fill, point, prelude::*, px, size, white,
};

use super::Session;
use super::preview::Previews;
use super::selection::{SelectionState, WindowPart};
use crate::geometry::{PointF, RectF};

/// Deckkraft der Abdunkelung außerhalb der Auswahl.
const DIM_OPACITY: f32 = 0.35;
/// Abstand der Maße vom Mauszeiger, und ihr Platzbedarf für das Ausweichen am Rand.
const LABEL_GAP: f32 = 12.;
const LABEL_WIDTH: f32 = 110.;
const LABEL_HEIGHT: f32 = 24.;

pub(super) struct OverlayView {
    pub display: u32,
    /// `None`, sobald das Overlay schließt.
    pub image: Option<Arc<RenderImage>>,
    pub dim: bool,
    pub crosshair: bool,
    pub state: Entity<SelectionState>,
    pub previews: Entity<Previews>,
    pub session: Rc<Session>,
}

impl Render for OverlayView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let label = state.size_label().zip(state.drag_point(self.display));
        let front = state.window_part(self.display).and_then(|part| {
            let image = self.previews.read(cx).image(part.id)?;
            Some((part, image.clone()))
        });
        let picture = Picture {
            image: self.image.clone(),
            dim: self.dim,
            highlight: state.highlight(self.display),
            front,
            crosshair: state
                .crosshair(self.display)
                .filter(|_| self.crosshair)
                .map(to_pixels),
        };
        let input = Input {
            display: self.display,
            state: self.state.clone(),
            session: self.session.clone(),
        };
        div()
            .relative()
            .size_full()
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        picture.paint(bounds, window);
                        input.listen(window);
                    },
                )
                .size_full(),
            )
            .children(label.map(|(text, at)| {
                let at = label_origin(to_pixels(at), window.viewport_size());
                div()
                    .absolute()
                    .left(at.x)
                    .top(at.y)
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .bg(black().opacity(0.75))
                    .text_color(white())
                    .text_xs()
                    .whitespace_nowrap()
                    .child(text)
            }))
    }
}

/// Alles unter den Maßen, in Malreihenfolge.
struct Picture {
    image: Option<Arc<RenderImage>>,
    dim: bool,
    highlight: Option<RectF>,
    /// Das Fenster unter dem Mauszeiger, sobald sein Bild geladen ist.
    front: Option<(WindowPart, Arc<RenderImage>)>,
    crosshair: Option<Point<Pixels>>,
}

/// Was über dem Standbild liegt, in Malreihenfolge.
#[derive(Debug, PartialEq)]
struct Layers {
    dimmed: Vec<Bounds<Pixels>>,
    /// Ausschnitt und ganzer Rahmen des Fensterbilds.
    front: Option<(Bounds<Pixels>, Bounds<Pixels>)>,
    outline: Option<Bounds<Pixels>>,
}

/// Ohne Fensterbild bleibt `highlight` hell. Mit Fensterbild ist alles darunter
/// dunkel, sonst schienen durch seine runden Ecken helle Reste des Standbilds.
fn layers(
    bounds: Bounds<Pixels>,
    dim: bool,
    highlight: Option<RectF>,
    front: Option<WindowPart>,
) -> Layers {
    let outline = highlight.map(to_bounds);
    let dimmed = match outline {
        _ if !dim => Vec::new(),
        Some(hole) if front.is_none() => around(bounds, hole).to_vec(),
        _ => vec![bounds],
    };
    Layers {
        dimmed,
        front: front.map(|part| (to_bounds(part.visible), to_bounds(part.frame))),
        outline,
    }
}

impl Picture {
    fn paint(self, bounds: Bounds<Pixels>, window: &mut Window) {
        if let Some(image) = self.image
            && let Err(err) =
                window.paint_image(bounds, bounds, Corners::default(), image, 0, false)
        {
            eprintln!("Standbild konnte nicht gezeichnet werden: {err:#}");
        }
        let (part, front_image) = self.front.unzip();
        let layers = layers(bounds, self.dim, self.highlight, part);
        for area in layers.dimmed {
            window.paint_quad(fill(area, black().opacity(DIM_OPACITY)));
        }
        if let Some(((visible, frame), image)) = layers.front.zip(front_image)
            && let Err(err) =
                window.paint_image(visible, frame, Corners::default(), image, 0, false)
        {
            eprintln!("Fensterbild konnte nicht gezeichnet werden: {err:#}");
        }
        if let Some(hole) = layers.outline {
            // Heller Rahmen in dunklem, damit er auf jedem Untergrund auffällt.
            paint_frame(hole.dilate(px(2.)), black().opacity(0.5), window);
            paint_frame(hole.dilate(px(1.)), white(), window);
        }
        if let Some(at) = self.crosshair {
            let full = bounds.size;
            for (offset, colour) in [(px(1.), black().opacity(0.5)), (px(0.), white())] {
                window.paint_quad(fill(
                    Bounds::new(point(at.x + offset, px(0.)), size(px(1.), full.height)),
                    colour,
                ));
                window.paint_quad(fill(
                    Bounds::new(point(px(0.), at.y + offset), size(full.width, px(1.))),
                    colour,
                ));
            }
        }
    }
}

/// Die vier Streifen von `outer` rund um `hole`, ohne Überlappung.
fn around(outer: Bounds<Pixels>, hole: Bounds<Pixels>) -> [Bounds<Pixels>; 4] {
    [
        Bounds::from_corners(outer.origin, point(outer.right(), hole.top())),
        Bounds::from_corners(point(outer.left(), hole.bottom()), outer.bottom_right()),
        Bounds::from_corners(
            point(outer.left(), hole.top()),
            point(hole.left(), hole.bottom()),
        ),
        Bounds::from_corners(
            point(hole.right(), hole.top()),
            point(outer.right(), hole.bottom()),
        ),
    ]
}

/// Ein Rahmen von 1 Punkt Breite am inneren Rand von `outer`.
fn paint_frame(outer: Bounds<Pixels>, colour: Hsla, window: &mut Window) {
    for edge in around(outer, outer.dilate(px(-1.))) {
        window.paint_quad(fill(edge, colour));
    }
}

/// Unten rechts vom Mauszeiger, am Rand auf die andere Seite.
fn label_origin(at: Point<Pixels>, window: gpui::Size<Pixels>) -> Point<Pixels> {
    let place = |at: Pixels, length: f32, end: Pixels| {
        let after = at + px(LABEL_GAP);
        if after + px(length) > end {
            at - px(LABEL_GAP + length)
        } else {
            after
        }
    };
    point(
        place(at.x, LABEL_WIDTH, window.width),
        place(at.y, LABEL_HEIGHT, window.height),
    )
}

/// Mauseingaben eines Fensters. Am Fenster statt an einem Element angemeldet,
/// weil macOS beim Ziehen auch Punkte außerhalb des Fensters meldet.
struct Input {
    display: u32,
    state: Entity<SelectionState>,
    session: Rc<Session>,
}

impl Input {
    fn listen(self, window: &mut Window) {
        let Input {
            display,
            state,
            session,
        } = self;

        window.on_mouse_event({
            let state = state.clone();
            move |event: &MouseMoveEvent, phase, _, cx: &mut App| {
                if phase == DispatchPhase::Bubble {
                    state.update(cx, |state, cx| {
                        state.mouse_move(display, to_point(event.position));
                        cx.notify();
                    });
                }
            }
        });
        window.on_mouse_event({
            let state = state.clone();
            let session = session.clone();
            move |event: &MouseDownEvent, phase, _, cx: &mut App| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                match event.button {
                    MouseButton::Left => state.update(cx, |state, cx| {
                        state.mouse_down(display, to_point(event.position));
                        cx.notify();
                    }),
                    MouseButton::Right => {
                        let selection = state.update(cx, |state, _| state.cancel());
                        session.end(selection);
                    }
                    _ => {}
                }
            }
        });
        window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx: &mut App| {
            // GPUI meldet das Loslassen bei gedrückter Ctrl-Taste als rechte Taste.
            // Ein echter Rechtsklick hat vorher schon abgebrochen.
            if phase != DispatchPhase::Bubble
                || !matches!(event.button, MouseButton::Left | MouseButton::Right)
            {
                return;
            }
            let selection = state.update(cx, |state, cx| {
                state.mouse_move(display, to_point(event.position));
                cx.notify();
                state.mouse_up()
            });
            if let Some(selection) = selection {
                session.end(selection);
            }
        });
    }
}

pub(super) fn to_point(p: Point<Pixels>) -> PointF {
    PointF {
        x: f64::from(p.x.as_f32()),
        y: f64::from(p.y.as_f32()),
    }
}

fn to_bounds(r: RectF) -> Bounds<Pixels> {
    Bounds::new(
        point(px(r.x as f32), px(r.y as f32)),
        size(px(r.w as f32), px(r.h as f32)),
    )
}

fn to_pixels(p: PointF) -> Point<Pixels> {
    point(px(p.x as f32), px(p.y as f32))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> RectF {
        RectF { x, y, w, h }
    }

    /// Ein Fenster, das links über den Monitor hinausragt.
    fn part() -> WindowPart {
        WindowPart {
            id: 7,
            frame: rect(-100., 50., 300., 200.),
            visible: rect(0., 50., 200., 200.),
        }
    }

    fn screen() -> Bounds<Pixels> {
        to_bounds(rect(0., 0., 1000., 800.))
    }

    #[test]
    fn highlight_stays_bright_until_the_window_image_is_there() {
        let visible = part().visible;
        let layers = layers(screen(), true, Some(visible), None);
        assert_eq!(layers.dimmed, around(screen(), to_bounds(visible)));
        assert_eq!(layers.front, None);
        assert_eq!(layers.outline, Some(to_bounds(visible)));
    }

    #[test]
    fn window_image_lies_clipped_on_the_dimmed_screen() {
        let layers = layers(screen(), true, Some(part().visible), Some(part()));
        assert_eq!(layers.dimmed, [screen()]);
        assert_eq!(
            layers.front,
            Some((to_bounds(part().visible), to_bounds(part().frame)))
        );
        assert_eq!(layers.outline, Some(to_bounds(part().visible)));
    }

    #[test]
    fn without_dimming_nothing_is_dimmed() {
        for front in [None, Some(part())] {
            let layers = layers(screen(), false, Some(part().visible), front);
            assert_eq!(layers.dimmed, []);
            assert_eq!(layers.front.is_some(), front.is_some());
        }
    }

    #[test]
    fn everything_is_dimmed_without_a_highlight() {
        let layers = layers(screen(), true, None, None);
        assert_eq!(layers.dimmed, [screen()]);
        assert_eq!(layers.outline, None);
    }
}
