//! Zuschneiden und „Original“. Solange der Rahmen offen ist, gehört ihm die Maus.

use gpui::{App, BorderStyle, Context, KeyBinding, PaintQuad, actions, black, fill, outline};
use gpui_component::ActiveTheme as _;

use super::canvas::{View, handle_mark};
use super::tools::{Drag, Grip, SLACK, Tool, Track, What, grips, nearest};
use super::{CROPPING, EditorWindow};
use crate::edit::{self, Edits, Handle, PixelRect, Rect, Shape};

/// So dunkel ist, was der Rahmen wegschneidet.
const DIM: f32 = 0.5;

actions!(editor, [TakeCrop]);

/// Ein offener Rahmen.
#[derive(Clone, Copy)]
pub(super) struct OpenCrop {
    /// Wie er sich geöffnet hat. Unberührt ist er kein Schritt, auch wenn sich der
    /// gespeicherte Zuschnitt inzwischen von außen geändert hat.
    opened: PixelRect,
    pub(super) frame: PixelRect,
}

pub(super) fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("enter", TakeCrop, Some(CROPPING))]);
}

/// Der Rahmen nach diesem Weg der Maus. `None`, wenn dabei keiner entsteht.
pub(super) fn dragged(track: &Track, before: PixelRect, image: PixelRect) -> Option<PixelRect> {
    let (from, to) = (track.from, track.to);
    let (w, h) = (image.w, image.h);
    let Some(handle) = track.handle else {
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        return Some(edit::moved_crop(before, dx, dy, w, h));
    };
    // Ganz neben dem Bild aufgezogen träfe er nichts davon.
    let beside =
        |from: f64, to: f64, length: u32| from.max(to) <= 0. || from.min(to) >= f64::from(length);
    if is_new(before) && (beside(from.x, to.x, w) || beside(from.y, to.y, h)) {
        return None;
    }
    let drag = if track.constrain {
        edit::square_crop
    } else {
        edit::dragged_crop
    };
    Some(drag(before, handle, track.target(), w, h))
}

/// Ein neuer Rahmen beginnt als Punkt.
pub(super) fn is_new(before: PixelRect) -> bool {
    before.w == 0
}

fn frame_grips(frame: PixelRect, view: &View) -> Vec<Grip> {
    let rect = Rect::from(frame);
    grips(&Shape::Rect { rect, line: 0. }, 1., view)
}

/// Der offene Rahmen, und dunkel, was er wegschneidet. Das gibt es nur im Fenster.
pub(super) fn marks(frame: PixelRect, view: &View, cx: &App) -> Vec<PaintQuad> {
    let accent = cx.theme().blue;
    let dark = view
        .around(frame)
        .map(|area| fill(area, black().opacity(DIM)));
    let border = outline(view.pixels_in_window(frame), accent, BorderStyle::Solid);
    let handles = frame_grips(frame, view).into_iter();
    dark.chain([border])
        .chain(handles.map(|grip| handle_mark(grip.shown, accent)))
        .collect()
}

impl EditorWindow {
    /// Das ganze Original, `None` ohne Bild.
    pub(super) fn whole(&self) -> Option<PixelRect> {
        self.original().map(|original| PixelRect {
            x: 0,
            y: 0,
            w: original.width,
            h: original.height,
        })
    }

    /// Öffnet den Rahmen um den bisherigen Ausschnitt und zeigt das ganze Original.
    pub(super) fn open_crop(&mut self) {
        let frame = self.edits.crop.or(self.whole());
        self.cropping = self.whole().and(frame).map(|frame| OpenCrop {
            opened: frame,
            frame,
        });
        self.show(self.edits.clone());
        self.view.fit();
    }

    /// Verwirft den Rahmen samt Werkzeug und zeigt den gültigen Ausschnitt. `false`
    /// ohne offenen Rahmen.
    pub(super) fn close_crop(&mut self, cx: &mut Context<Self>) -> bool {
        let was_open = self.cropping.take().is_some();
        if was_open {
            self.tool = Tool::Select;
            self.show(self.edits.clone());
            self.view.fit();
            cx.notify();
        }
        was_open
    }

    /// Übernimmt den offenen Rahmen als einen Schritt.
    pub(super) fn finish_crop(&mut self, cx: &mut Context<Self>) {
        let (Some(OpenCrop { opened, frame }), Some(whole)) = (self.cropping, self.whole()) else {
            return;
        };
        self.close_crop(cx);
        // Unberührt bleibt alles, auch ein Zuschnitt so groß wie das Bild.
        if frame != opened {
            let mut edits = self.edits.clone();
            edits.crop = (frame != whole).then_some(frame);
            self.apply(edits, cx);
        }
    }

    /// Übernimmt alles Offene, bevor das Bild weitergegeben wird. Anders als beim
    /// Schließen zählt dazu der Zuschnittrahmen.
    pub fn finish_input(&mut self, cx: &mut Context<Self>) {
        self.commit(cx);
        self.finish_crop(cx);
    }

    /// Der Rahmen, wie er gerade zu sehen ist.
    pub(super) fn shown_frame(&self) -> Option<PixelRect> {
        let dragged = self.drag.as_ref().and_then(|drag| match drag.what {
            What::Frame { now, .. } => now,
            What::Object { .. } => None,
        });
        dragged.or(self.cropping.map(|crop| crop.frame))
    }

    /// Ein Druck mit der Maus: Griff, Verschieben oder ein neuer Rahmen.
    pub(super) fn crop_mouse_down(&mut self, mut track: Track, cx: &mut Context<Self>) {
        let (Some(OpenCrop { frame, .. }), Some(whole)) = (self.cropping, self.whole()) else {
            return;
        };
        let mut before = frame;
        if let Some(grip) = nearest(frame_grips(frame, &self.view), track.at) {
            track.grab(&grip);
        } else if frame == whole || !self.is_in_frame(frame, track.from) {
            // Das ganze Bild lässt sich nicht verschieben, darin beginnt ein neuer.
            let start = |at: f64, length: u32| at.round().clamp(0., length.into()) as u32;
            before = PixelRect {
                x: start(track.from.x, whole.w),
                y: start(track.from.y, whole.h),
                w: 0,
                h: 0,
            };
            track.handle = Some(Handle::BottomRight);
        }
        let what = What::Frame { before, now: None };
        self.drag = Some(Drag { track, what });
        cx.notify();
    }

    /// Ein schmaler Rahmen ist zum Verschieben so breit wie der Spielraum.
    fn is_in_frame(&self, frame: PixelRect, at: edit::Point) -> bool {
        let slack = self.view.image_pixels(SLACK);
        let within = |at: f64, start: u32, length: u32| {
            let half = f64::from(length) / 2.;
            (at - f64::from(start) - half).abs() <= half.max(slack)
        };
        within(at.x, frame.x, frame.w) && within(at.y, frame.y, frame.h)
    }

    /// Entfernt alle Objekte und den Zuschnitt als einen Schritt. Offenes verfällt,
    /// ⌘Z bringt den gespeicherten Stand davor zurück.
    pub(super) fn restore_original(&mut self, cx: &mut Context<Self>) {
        if self.drag.is_some() || self.edits.is_empty() {
            return;
        }
        if self.typing.take().is_some() {
            self.tool = Tool::Select;
        }
        self.close_crop(cx);
        self.apply(Edits::default(), cx);
    }
}
