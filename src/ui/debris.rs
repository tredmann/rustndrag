//! Zeichnet, was von gelöschten Aufnahmen noch kurz zu sehen ist: Das Bild zerfällt in
//! Stücke, seine Kachel verblasst.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    Bounds, Context, Div, ObjectFit, Pixels, RenderImage, SharedString, Task, Window, div, img,
    prelude::*,
};

use super::grid::{TileLook, tile_frame, tile_labels};
use super::motion::{self, Shard};

#[cfg(test)]
mod tests;

/// Eine gelöschte Aufnahme, wie sie zuletzt zu sehen war. Alles in Koordinaten des
/// Fensters.
pub(super) struct Remains {
    pub tile: Bounds<Pixels>,
    pub name: SharedString,
    pub size: SharedString,
    pub look: TileLook,
    /// Fehlt ohne Vorschaubild.
    pub picture: Option<(Arc<RenderImage>, Bounds<Pixels>)>,
}

struct Piece {
    remains: Remains,
    /// Leer bei reduzierter Bewegung, dann verblasst das Bild mit der Kachel.
    shards: Vec<Shard>,
    delay: Duration,
    /// Unterscheidet alles, was gerade zu sehen ist.
    number: usize,
}

/// Was zusammen gelöscht wurde.
struct Batch {
    pieces: Vec<Piece>,
    started: Instant,
    _end: Task<()>,
}

pub(super) struct Debris {
    batches: Vec<Batch>,
    /// Die nächste Nummer. Zählt wieder ab 0, wenn nichts mehr zu sehen ist.
    next: usize,
}

impl Debris {
    pub fn new(cx: &mut Context<Self>) -> Debris {
        cx.on_release(|this, cx| {
            for batch in this.batches.drain(..) {
                batch.release(cx);
            }
        })
        .detach();
        Debris {
            batches: Vec::new(),
            next: 0,
        }
    }

    /// Jedes Löschen läuft für sich, ein neues unterbricht das vorige nicht.
    pub fn add(&mut self, remains: Vec<Remains>, cx: &mut Context<Self>) {
        if remains.is_empty() {
            return;
        }
        if self.batches.is_empty() {
            self.next = 0;
        }
        let first = self.next;
        self.next += remains.len();
        let pictures = remains.iter().filter(|r| r.picture.is_some()).count();
        let mut falling = 0;
        let pieces: Vec<Piece> = remains
            .into_iter()
            .zip(first..)
            .map(|(remains, number)| {
                let mut piece = Piece {
                    remains,
                    shards: Vec::new(),
                    delay: Duration::ZERO,
                    number,
                };
                if let (Some((_, bounds)), false) = (&piece.remains.picture, cx.reduce_motion()) {
                    piece.shards = motion::shatter(*bounds, pictures, number);
                    piece.delay = motion::shatter_delay(falling, pictures);
                    falling += 1;
                }
                piece
            })
            .collect();
        let started = cx.background_executor().now();
        let longest = pieces.iter().map(Piece::duration).max();
        let timer = cx.background_executor().timer(longest.unwrap_or_default());
        let end = cx.spawn(async move |this, cx| {
            timer.await;
            // Scheitert nur, wenn das Fenster inzwischen geschlossen ist.
            this.update(cx, |this, cx| this.ended(first, cx)).ok();
        });
        self.batches.push(Batch {
            pieces,
            started,
            _end: end,
        });
        cx.notify();
    }

    /// `first` ist die erste Nummer des Löschens, das fertig ist.
    fn ended(&mut self, first: usize, cx: &mut Context<Self>) {
        let is_over = |batch: &mut Batch| batch.pieces[0].number == first;
        for batch in self.batches.extract_if(.., is_over) {
            batch.release(cx);
        }
        cx.notify();
    }
}

impl Batch {
    /// Gibt auch die Texturen frei.
    fn release(self, cx: &mut gpui::App) {
        for piece in self.pieces {
            if let Some((image, _)) = piece.remains.picture {
                cx.drop_image(image, None);
            }
        }
    }
}

impl Piece {
    fn duration(&self) -> Duration {
        if self.shards.is_empty() {
            motion::TILE_FADE
        } else {
            self.delay + motion::SHATTER
        }
    }

    fn tile(&self, elapsed: Duration, cx: &gpui::App) -> Option<Div> {
        let opacity = motion::tile_opacity(elapsed);
        if opacity == 0. {
            return None;
        }
        let Remains {
            tile,
            name,
            size,
            look,
            picture,
        } = &self.remains;
        let selected = *look == TileLook::Selected;
        let number = self.number;
        let picture = picture.as_ref().filter(|_| self.shards.is_empty());
        let picture = picture.map(|(image, bounds)| {
            let bounds = *bounds - tile.origin;
            placed(bounds)
                .debug_selector(move || format!("gone-picture-{number}"))
                .child(img(image.clone()).size_full())
        });
        Some(
            placed(*tile)
                .debug_selector(move || format!("gone-{number}"))
                .opacity(opacity)
                .flex()
                .flex_col()
                .items_center()
                .child(tile_frame(f32::from(tile.size.width), *look, cx))
                .children(tile_labels(name.clone(), size.clone(), selected, cx))
                .children(picture),
        )
    }

    fn shards(&self, elapsed: Duration) -> impl Iterator<Item = Div> {
        let elapsed = elapsed.saturating_sub(self.delay);
        let picture = self.remains.picture.iter();
        picture.flat_map(move |(image, picture)| {
            self.shards
                .iter()
                .enumerate()
                .filter_map(move |(index, shard)| {
                    let (pose, number) = (shard.pose(elapsed), self.number);
                    if pose.opacity == 0. {
                        return None;
                    }
                    // Das ganze Bild, so verschoben, dass nur der Ausschnitt zu sehen ist.
                    let part = shard.part();
                    let scale = pose.bounds.size.width / part.size.width;
                    let whole = Bounds {
                        origin: part.origin * -scale,
                        size: picture.size.map(|side| side * scale),
                    };
                    let whole = placed(whole)
                        .child(img(image.clone()).size_full().object_fit(ObjectFit::Fill));
                    Some(
                        placed(pose.bounds)
                            .debug_selector(move || format!("shard-{number}-{index}"))
                            .overflow_hidden()
                            .opacity(pose.opacity)
                            .child(whole),
                    )
                })
        })
    }
}

fn placed(bounds: Bounds<Pixels>) -> Div {
    div()
        .absolute()
        .left(bounds.origin.x)
        .top(bounds.origin.y)
        .w(bounds.size.width)
        .h(bounds.size.height)
}

impl Render for Debris {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.batches.is_empty() {
            window.request_animation_frame();
        }
        let now = cx.background_executor().now();
        let pieces = || {
            let batches = self.batches.iter();
            batches.flat_map(|batch| {
                let elapsed = now - batch.started;
                batch.pieces.iter().map(move |piece| (piece, elapsed))
            })
        };
        // Keine Kachel verdeckt Stücke.
        let tiles: Vec<Div> = pieces()
            .filter_map(|(piece, elapsed)| piece.tile(elapsed, cx))
            .collect();
        let shards: Vec<Div> = pieces()
            .flat_map(|(piece, elapsed)| piece.shards(elapsed))
            .collect();
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .overflow_hidden()
            .children(tiles)
            .children(shards)
    }
}
