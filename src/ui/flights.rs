//! Zeichnet über einem Fenster die Bilder, die beim Kopieren und Herausziehen fliegen,
//! und weiß, wann das Kopiersymbol ein Häkchen ist.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Bounds, Context, Div, Pixels, Point,
    RenderImage, Size, Task, WeakEntity, Window, canvas, div, img, prelude::*, px,
};

use super::motion::{self, Pose, Track};
use super::{icons, theme};

#[cfg(test)]
mod tests;

/// Kantenlänge des Kopiersymbols.
const SIGN: f32 = 16.;

/// Wo ein Element beim letzten Zeichnen lag.
pub(super) type Place = Rc<Cell<Option<Bounds<Pixels>>>>;

/// Merkt sich in `place`, wo das umgebende Element liegt.
pub(super) fn record(place: &Place) -> impl IntoElement + use<> {
    let place = place.clone();
    canvas(move |bounds, _, _| place.set(Some(bounds)), |_, _, _, _| {})
        .absolute()
        .top_0()
        .left_0()
        .size_full()
}

/// Wovon sich der Abzug eines kopierten Bilds löst.
pub(super) enum CopyFrom {
    /// Vom Bild in der Library.
    Tile(Bounds<Pixels>),
    /// Vom offenen Bild im Editor.
    Picture {
        center: Point<Pixels>,
        size: Size<Pixels>,
    },
}

/// Ein gerade kopiertes Bild. Solange es das gibt, ist das Kopiersymbol ein Häkchen.
pub(super) struct Mark {
    /// Jedes Häkchen hat eine neue, damit es sich neu zeichnet.
    pub number: u64,
    pub id: String,
    started: Instant,
}

impl Mark {
    /// Bei reduzierter Bewegung blendet das Häkchen ein und aus.
    pub fn opacity(&self, cx: &App) -> f32 {
        if cx.reduce_motion() {
            motion::check_opacity(cx.background_executor().now() - self.started)
        } else {
            1.
        }
    }
}

struct Sheet {
    image: Arc<RenderImage>,
    track: Track,
}

pub(super) struct Flights {
    /// Sie starten zusammen, ein neuer Flug ersetzt sie alle.
    sheets: Vec<Sheet>,
    started: Instant,
    /// Die Aufnahme, deren Abzug noch zum Kopiersymbol unterwegs ist.
    arriving: Option<String>,
    mark: Option<Mark>,
    marks: u64,
    target: Place,
    /// Beendet den Flug oder das Häkchen.
    end: Task<()>,
}

impl Flights {
    pub fn new(cx: &mut Context<Self>) -> Flights {
        cx.on_release(|this, cx| this.release(cx)).detach();
        Flights {
            sheets: Vec::new(),
            started: cx.background_executor().now(),
            arriving: None,
            mark: None,
            marks: 0,
            target: Place::default(),
            end: Task::ready(()),
        }
    }

    /// Wo das Kopiersymbol liegt. Das Fenster leert den Platz vor jedem Zeichnen,
    /// `record` füllt ihn wieder.
    pub fn target(&self) -> &Place {
        &self.target
    }

    pub fn mark(&self) -> Option<&Mark> {
        self.mark.as_ref()
    }

    /// Das Bild liegt in der Zwischenablage. Ohne `start`, ohne Kopiersymbol oder bei
    /// reduzierter Bewegung beginnt gleich das Häkchen.
    pub fn copied(
        &mut self,
        id: &str,
        start: Option<(Arc<RenderImage>, CopyFrom)>,
        cx: &mut Context<Self>,
    ) {
        self.mark = None;
        let target = self.target.get().filter(|_| !cx.reduce_motion());
        let (Some((image, from)), Some(target)) = (start, target) else {
            self.release(cx);
            return self.check(id.to_string(), cx);
        };
        let track = match from {
            CopyFrom::Tile(from) => Track::copy_from_tile(from, target.center()),
            CopyFrom::Picture { center, size } => {
                Track::copy_over_picture(center, size, target.center())
            }
        };
        self.fly(vec![(image, track)], Some(id.to_string()), cx);
    }

    /// Im Fenster losgelassene Bilder kehren zurück.
    pub fn send_home(&mut self, sheets: Vec<(Arc<RenderImage>, Track)>, cx: &mut Context<Self>) {
        if !sheets.is_empty() && !cx.reduce_motion() {
            self.mark = None;
            self.fly(sheets, None, cx);
        }
    }

    fn fly(
        &mut self,
        sheets: Vec<(Arc<RenderImage>, Track)>,
        arriving: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.release(cx);
        self.arriving = arriving;
        self.sheets = sheets
            .into_iter()
            .map(|(image, track)| Sheet { image, track })
            .collect();
        self.start(cx);
    }

    /// Die Bewegung der `sheets` beginnt jetzt.
    fn start(&mut self, cx: &mut Context<Self>) {
        self.started = cx.background_executor().now();
        let longest = self.sheets.iter().map(|sheet| sheet.track.duration()).max();
        let timer = cx.background_executor().timer(longest.unwrap_or_default());
        self.end = cx.spawn(async move |this, cx| {
            timer.await;
            // Scheitert nur, wenn das Fenster inzwischen geschlossen ist.
            this.update(cx, |this, cx| this.landed(cx)).ok();
        });
        cx.notify();
    }

    fn landed(&mut self, cx: &mut Context<Self>) {
        let arrived = self.arriving.take();
        self.release(cx);
        cx.notify();
        if let Some(id) = arrived {
            self.check(id, cx);
        }
    }

    fn check(&mut self, id: String, cx: &mut Context<Self>) {
        self.marks += 1;
        self.mark = Some(Mark {
            number: self.marks,
            id,
            started: cx.background_executor().now(),
        });
        let timer = cx.background_executor().timer(motion::CHECK);
        self.end = cx.spawn(async move |this, cx| {
            timer.await;
            this.update(cx, |this, cx| {
                this.mark = None;
                cx.notify();
            })
            .ok();
        });
        cx.notify();
    }

    /// Das Kopiersymbol ist verschwunden: Der Abzug blendet aus, wo er gerade ist.
    fn target_lost(&mut self, cx: &mut Context<Self>) {
        if self.arriving.take().is_none() {
            return;
        }
        let elapsed = cx.background_executor().now() - self.started;
        for sheet in &mut self.sheets {
            sheet.track = Track::fade_out(sheet.track.pose(elapsed));
        }
        self.start(cx);
    }

    /// Gibt auch die Texturen frei. Zeichnet das Raster ein Bild noch, lädt GPUI es neu.
    fn release(&mut self, cx: &mut App) {
        self.arriving = None;
        for sheet in self.sheets.drain(..) {
            cx.drop_image(sheet.image, None);
        }
    }

    /// Läuft nach allem anderen im Fenster, das Kopiersymbol hat sich also gemeldet.
    fn watch_target(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (place, flights): (_, WeakEntity<Self>) = (self.target.clone(), cx.weak_entity());
        canvas(
            move |_, _, cx| {
                if place.get().is_none() {
                    cx.defer(move |cx| {
                        flights.update(cx, |this, cx| this.target_lost(cx)).ok();
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_0()
    }
}

/// Ein Bild mit Schatten, `bounds` zählt ab dem umgebenden Element. Nimmt keine Maus an.
pub(super) fn sheet(image: Arc<RenderImage>, pose: Pose) -> Div {
    let Pose { bounds, opacity } = pose;
    div()
        .absolute()
        .left(bounds.origin.x)
        .top(bounds.origin.y)
        .w(bounds.size.width)
        .h(bounds.size.height)
        .opacity(opacity)
        .shadow(theme::floating_shadow())
        .child(img(image).size_full())
}

/// Das Kopiersymbol oder, mit `mark`, das Häkchen. Es wird von links aufgedeckt, als
/// zöge es jemand.
pub(super) fn copy_sign(mark: Option<&Mark>, cx: &App) -> AnyElement {
    let Some(mark) = mark else {
        return icons::copy().size(px(SIGN)).into_any_element();
    };
    let drawn = Animation::new(motion::CHECK_DRAWN);
    div()
        .debug_selector(|| "copy-check".to_string())
        .size(px(SIGN))
        .opacity(mark.opacity(cx))
        .child(
            div()
                .h_full()
                .overflow_hidden()
                .child(icons::check().size(px(SIGN)))
                .with_animation(("check", mark.number), drawn, |check, done| {
                    check.w(px(SIGN * done))
                }),
        )
        .into_any_element()
}

impl Render for Flights {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let elapsed = cx.background_executor().now() - self.started;
        if !self.sheets.is_empty() || (self.mark.is_some() && cx.reduce_motion()) {
            window.request_animation_frame();
        }
        let watch = self.arriving.is_some().then(|| self.watch_target(cx));
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .children(self.sheets.iter().enumerate().map(|(index, flying)| {
                sheet(flying.image.clone(), flying.track.pose(elapsed))
                    .debug_selector(move || format!("flight-{index}"))
            }))
            .children(watch)
    }
}
