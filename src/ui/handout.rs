//! Weitergeben aus Library und Editor: Kopieren und Herausziehen.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::mpsc::{self, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use gpui::{
    App, AppContext as _, AsyncApp, Bounds, Context, Div, ExternalDragPayload, FileDragPaths,
    Pixels, Point, RenderImage, SharedString, Stateful, Task, WeakEntity, Window, div, prelude::*,
    px, white,
};

use super::app::AppState;
use super::flights;
use super::jobs::Job;
use super::motion::{self, Track};
use super::strings;
use super::theme;
use crate::library::{Entry, Output, OutputError};
use crate::output;

/// Reicht zum Klonen der Dateien auf demselben Volume mit großem Abstand. Der
/// Zeiger hat das Fenster dann schon verlassen, länger soll die App nicht stehen.
const DRAG_WAIT: Duration = Duration::from_secs(2);

/// Legt das Bild dieser Aufnahme in die Zwischenablage, sobald ihr neuester Stand
/// gespeichert ist. Klappt das nicht, bleibt sie, wie sie war, und `source` zeigt
/// den Grund.
pub(super) fn copy<S: DragSource>(source: WeakEntity<S>, id: &str, cx: &mut App) {
    let model = AppState::model(cx);
    let (entry, store, job, applied) = {
        let model = model.read(cx);
        let (Some(entry), Some(store)) = (model.entry(id), model.store()) else {
            return;
        };
        let Some(job) = model.jobs().start(Job::Copy) else {
            return;
        };
        let applied = model.edits_applied(id);
        (entry.clone(), store.clone(), job, applied)
    };
    let number = model.update(cx, |model, _| model.next_copy());
    cx.spawn(async move |cx| {
        let (entry, copied) = cx
            .background_spawn(async move {
                let copied = async {
                    let output = store.output(&entry).await?;
                    let item = output::clipboard_item(&output.path);
                    Ok::<_, OutputError>((output, item))
                };
                let copied = copied.await;
                (entry, copied)
            })
            .await;
        let item = copied.and_then(|(output, item)| {
            cx.update(|cx| output_ready(&source, &entry, applied, &output, cx));
            Ok((item?, output.path))
        });
        cx.update(|cx| match item {
            // Ein späteres Kopieren war schneller, weil es nicht warten musste.
            Ok(_) if !model.read(cx).is_newest_copy(number) => {}
            Ok((item, path)) => {
                cx.write_to_clipboard(item);
                let copied = Copied {
                    entry,
                    path,
                    number,
                };
                // Ohne Ansicht gibt es auch nichts zu zeigen.
                source
                    .update(cx, |source, cx| source.copied(copied, cx))
                    .ok();
            }
            Err(err) => {
                job.fail();
                show_message(&source, strings::copy_failed(&err).into(), cx);
            }
        });
        drop(job);
    })
    .detach();
}

/// Eine gelungene Kopie.
pub(super) struct Copied {
    pub entry: Entry,
    /// Die kopierte Datei.
    pub path: PathBuf,
    /// Für `LibraryModel::is_newest_copy`.
    pub number: u64,
}

/// Übergibt das Bild dem Modell. Einen entfallenen Zuschnitt meldet es selbst, zu
/// sehen sein muss das auch, wenn `source` schon zu ist oder die App gerade endet.
fn output_ready<S: DragSource>(
    source: &WeakEntity<S>,
    entry: &Entry,
    applied: u64,
    output: &Output,
    cx: &mut App,
) {
    AppState::model(cx).update(cx, |model, cx| {
        model.output_ready(entry, applied, output, cx)
    });
    if output.crop_dropped && (is_closed(source, cx) || AppState::jobs(cx).is_closed()) {
        AppState::show_reported(cx);
    }
}

fn is_closed<S: DragSource>(source: &WeakEntity<S>, cx: &App) -> bool {
    source
        .read_with(cx, |source, _| source.is_closed())
        .unwrap_or(true)
}

/// Zeigt die Meldung in `source`, oder in der Library, wenn es das nicht mehr gibt.
fn show_message<S: DragSource>(source: &WeakEntity<S>, message: SharedString, cx: &mut App) {
    let shown = source.update(cx, |source, cx| source.show_message(message.clone(), cx));
    if shown.is_err() {
        AppState::report(message, cx);
        AppState::show_reported(cx);
    }
}

/// Pfade, oder nichts nach einem gemeldeten Fehler oder einem neueren Ziehen.
type DragFiles = Result<Vec<PathBuf>, ()>;

/// Auch nach einem Absturz in einem anderen Thread, denn halbe Stände gibt es hier nicht.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Ordnet Vorbereitungen derselben Ziehdatei, denn jede räumt im Ordner der Aufnahme
/// auf und träfe sonst die Datei, die eine andere App gerade bekommt.
#[derive(Default)]
pub(super) struct Preparations {
    /// Je Id die Nummer der letzten.
    newest: Mutex<HashMap<String, u64>>,
    /// Gehalten, solange eine schreibt. Das geschieht nur im Hintergrund.
    writing: Mutex<()>,
}

impl Preparations {
    fn begin(&self, id: &str) -> u64 {
        let mut newest = lock(&self.newest);
        let number = newest.entry(id.to_string()).or_default();
        *number += 1;
        *number
    }

    fn write(&self) -> MutexGuard<'_, ()> {
        lock(&self.writing)
    }

    fn is_newest(&self, id: &str, number: u64) -> bool {
        lock(&self.newest).get(id) == Some(&number)
    }
}

/// Bereitet die Datei vor, bevor jemand zieht.
pub(super) fn prepare_ahead<S: DragSource>(
    source: WeakEntity<S>,
    entry: Entry,
    cx: &mut App,
) -> Task<Option<(String, OutputError)>> {
    prepare(source, vec![entry], |_| (), cx)
}

/// Bereitet die Ziehdateien im Hintergrund vor. `done` läuft auch dort, denn der
/// UI-Thread wartet vielleicht darauf. Zurück kommt ein Fehler mit dem Namen der
/// Aufnahme. Beginnt inzwischen eine neuere Vorbereitung, schreibt diese für dieselbe
/// Aufnahme nichts mehr: Ein Ziehen dazu ist dann schon zu Ende.
fn prepare<S: DragSource>(
    source: WeakEntity<S>,
    entries: Vec<Entry>,
    done: impl FnOnce(DragFiles) + Send + 'static,
    cx: &mut App,
) -> Task<Option<(String, OutputError)>> {
    let model = AppState::model(cx);
    let cache = AppState::cache_dir(cx).to_path_buf();
    let Some(store) = model.read(cx).store().cloned() else {
        return Task::ready(None);
    };
    let (applied, numbers, preparations) = {
        let model = model.read(cx);
        let preparations = model.preparations().clone();
        let applied: Vec<u64> = entries.iter().map(|e| model.edits_applied(&e.id)).collect();
        let numbers: Vec<u64> = entries.iter().map(|e| preparations.begin(&e.id)).collect();
        (applied, numbers, preparations)
    };
    // Ein entfallener Zuschnitt wird nur einmal gemeldet, vielleicht gerade hier. So
    // lange darf die App nicht enden.
    let job = AppState::jobs(cx).start(Job::Drag);
    cx.spawn(async move |cx| {
        let (outputs, failure) = cx
            .background_spawn(async move {
                let mut outputs = Vec::new();
                let mut files = Vec::new();
                let mut failure = None;
                let mut outdated = false;
                for (entry, number) in entries.into_iter().zip(numbers) {
                    let prepared = async {
                        let output = store.output(&entry).await?;
                        let file = {
                            let _writing = preparations.write();
                            preparations
                                .is_newest(&entry.id, number)
                                .then(|| output::prepare_drag_file(&entry, &output.path, &cache))
                        };
                        outputs.push((entry.clone(), output));
                        Ok::<_, OutputError>(file.transpose()?)
                    };
                    match prepared.await {
                        Ok(Some(file)) => files.push(file),
                        Ok(None) => outdated = true,
                        Err(err) => {
                            failure = Some((entry.meta.name, err));
                            break;
                        }
                    }
                }
                done(if failure.is_none() && !outdated {
                    Ok(files)
                } else {
                    Err(())
                });
                (outputs, failure)
            })
            .await;
        cx.update(|cx| {
            // Bei einem Fehler fehlen die letzten.
            for ((entry, output), applied) in outputs.iter().zip(applied) {
                output_ready(&source, entry, applied, output, cx);
            }
        });
        drop(job);
        failure
    })
}

/// Wert des laufenden Ziehens. GPUI verwirft ihn am Ende des Ziehens, auch außerhalb
/// des Fensters; daran ist es zu erkennen.
struct DraggedImages(Rc<()>);

/// Was eine Ansicht über ihr Herausziehen weiß.
#[derive(Default)]
pub(super) struct DragOut {
    pub(super) files: Option<mpsc::Receiver<DragFiles>>,
    /// Nummer des letzten Ziehens.
    pub(super) number: u64,
    /// Jedes Ziehen, dessen Dateien zu spät kamen. Das ist schon gemeldet.
    timed_out: HashSet<u64>,
    /// Lebt so lange wie das letzte Ziehen.
    running: Weak<()>,
    /// Alle Aufnahmen des letzten Ziehens.
    ids: HashSet<String>,
    /// Was davon am Zeiger hängt. Gehört der Ansicht, die es zeichnet.
    lifted: Weak<Lifted>,
}

impl DragOut {
    /// Ob `id` gerade aus dieser Ansicht gezogen wird, auch außerhalb des Fensters.
    pub fn is_dragging(&self, id: &str) -> bool {
        self.running.strong_count() > 0 && self.ids.contains(id)
    }

    /// Die Bilder am Zeiger und wo sie im Fenster liegen, leer ohne laufendes Ziehen.
    pub fn at_pointer(
        &self,
        pointer: Point<Pixels>,
        cx: &App,
    ) -> Vec<(String, Arc<RenderImage>, Bounds<Pixels>)> {
        if self.running.strong_count() == 0 || !cx.has_active_drag() {
            return Vec::new();
        }
        let Some(lifted) = self.lifted.upgrade() else {
            return Vec::new();
        };
        let elapsed = lifted.elapsed(cx);
        let placed = lifted.pictures.iter().map(|raised| {
            let bounds = raised.track.pose(elapsed).bounds + pointer;
            (raised.id.clone(), raised.image.clone(), bounds)
        });
        placed.collect()
    }
}

/// Woher ein gezogenes Bild kommt, in Koordinaten des Fensters.
pub(super) enum Start {
    Place(Bounds<Pixels>),
    Grip(Point<Pixels>),
    /// Sein Platz ist nicht zu sehen.
    Pointer,
}

pub(super) struct DragPicture {
    pub id: String,
    pub image: Arc<RenderImage>,
    pub start: Start,
}

/// Was beim Ziehen am Zeiger hängt.
#[derive(Default)]
pub(super) struct DragLook {
    pub label: SharedString,
    /// Das gezogene Bild zuerst, höchstens `motion::STACK`.
    pub pictures: Vec<DragPicture>,
}

/// Ein `DragLook` in Bewegung. Die Bahnen zählen ab dem Zeiger.
struct Lifted {
    label: SharedString,
    started: Instant,
    pictures: Vec<Raised>,
}

struct Raised {
    id: String,
    image: Arc<RenderImage>,
    rest: Bounds<Pixels>,
    track: Track,
}

impl Lifted {
    fn new(look: DragLook, pointer: Point<Pixels>, cx: &App) -> Lifted {
        let pictures = look.pictures.into_iter().enumerate();
        let pictures = pictures.map(|(index, picture)| {
            let size = picture.image.size(0).map(|side| px(i32::from(side) as f32));
            let rest = motion::rest(size, index);
            let track = match picture.start {
                _ if cx.reduce_motion() => Track::lift(rest, rest),
                Start::Place(place) => Track::lift(place - pointer, rest),
                Start::Grip(grip) => Track::grow(grip - pointer, rest),
                Start::Pointer => Track::lift(rest, rest),
            };
            Raised {
                id: picture.id,
                image: picture.image,
                rest,
                track,
            }
        });
        Lifted {
            label: look.label,
            started: cx.background_executor().now(),
            pictures: pictures.collect(),
        }
    }

    fn elapsed(&self, cx: &App) -> Duration {
        cx.background_executor().now() - self.started
    }

    fn is_moving(&self, cx: &App) -> bool {
        let elapsed = self.elapsed(cx);
        let mut tracks = self.pictures.iter().map(|raised| &raised.track);
        !cx.reduce_motion() && tracks.any(|track| elapsed < track.duration())
    }
}

/// Eine Ansicht, aus der sich Bilder ziehen lassen.
pub(super) trait DragSource: Sized + 'static {
    fn drag_out(&mut self) -> &mut DragOut;
    /// Das Bild liegt jetzt in der Zwischenablage.
    fn copied(&mut self, copied: Copied, cx: &mut Context<Self>);
    /// Zeigt eine Meldung dort, wo gezogen wurde.
    fn show_message(&mut self, message: SharedString, cx: &mut Context<Self>);
    /// Ob das Fenster zugeht oder schon zu ist, auch wenn es die Ansicht noch gibt.
    fn is_closed(&self) -> bool {
        false
    }
}

/// Macht `element` zum Anfasser. `begin` läuft beim Beginn des Ziehens, ruft
/// `begin_drag` auf und gibt zurück, was am Mauszeiger hängt.
pub(super) fn draggable<S: DragSource>(
    element: Stateful<Div>,
    source: WeakEntity<S>,
    begin: impl Fn(&mut S, Weak<()>, &mut Window, &mut Context<S>) -> DragLook + 'static,
) -> Stateful<Div> {
    let begun = source.clone();
    element
        .on_drag(
            DraggedImages(Rc::new(())),
            move |dragged: &DraggedImages, offset, window, cx| {
                let running = Rc::downgrade(&dragged.0);
                let lifted = begun.update(cx, |source, cx| {
                    let look = begin(source, running, window, cx);
                    let lifted = Rc::new(Lifted::new(look, window.mouse_position(), cx));
                    source.drag_out().lifted = Rc::downgrade(&lifted);
                    lifted
                });
                let lifted = lifted.unwrap_or_else(|_| {
                    // Die Ansicht ist schon weg.
                    Rc::new(Lifted::new(DragLook::default(), Point::default(), cx))
                });
                cx.new(|cx| AtPointer::new(lifted, offset, cx))
            },
        )
        .external_drag_payload(move |_: &DraggedImages, window, cx| {
            source
                .update(cx, |source, cx| drag_payload(source, window, cx))
                .ok()
                .flatten()
        })
}

/// Beginnt, die Dateien zu einem Ziehen vorzubereiten. `running` lebt so lange wie
/// das Ziehen.
pub(super) fn begin_drag<S: DragSource>(
    source: &mut S,
    entries: Vec<Entry>,
    running: Weak<()>,
    window: &mut Window,
    cx: &mut Context<S>,
) {
    let ids = entries.iter().map(|entry| entry.id.clone()).collect();
    let drag_out = source.drag_out();
    drag_out.running = running.clone();
    drag_out.ids = entries.iter().map(|entry| entry.id.clone()).collect();
    AppState::model(cx).update(cx, |model, _| model.set_dragged(running, ids));
    let (sender, receiver) = mpsc::channel();
    let drag_out = source.drag_out();
    drag_out.files = Some(receiver);
    drag_out.number += 1;
    let drag = drag_out.number;
    // Der Empfänger fehlt, wenn schon ein neues Ziehen begonnen hat.
    let done = move |files| {
        sender.send(files).ok();
    };
    // Bis ein Fehler gemeldet ist, darf die App auch ohne Fenster nicht enden.
    let job = AppState::jobs(cx).start(Job::Drag);
    let prepared = prepare(cx.weak_entity(), entries, done, cx);
    cx.spawn_in(window, async move |this, cx| {
        let Some((name, err)) = prepared.await else {
            return;
        };
        let handled = this.update_in(cx, |this, window, cx| {
            drag_failed(this, drag, &name, &err, window, cx)
        });
        if handled.is_err() {
            // Das Fenster ist zu.
            let source = this.clone();
            AsyncApp::update(cx, |cx| {
                show_message(&source, strings::drag_failed(&name, &err).into(), cx);
                AppState::show_reported(cx);
            });
        }
        drop(job);
    })
    .detach();
}

/// Die Dateien zum Ziehen Nummer `drag` ließen sich nicht vorbereiten. Ein
/// neueres Ziehen läuft weiter.
pub(super) fn drag_failed<S: DragSource>(
    source: &mut S,
    drag: u64,
    name: &str,
    err: &OutputError,
    window: &mut Window,
    cx: &mut Context<S>,
) {
    let message = strings::drag_failed(name, err);
    let drag_out = source.drag_out();
    if drag_out.timed_out.remove(&drag) {
        eprintln!("Nach Ablauf der Wartezeit: {message}");
        return;
    }
    if drag == drag_out.number {
        cx.stop_active_drag(window);
    }
    source.show_message(message.into(), cx);
}

/// Die vorbereiteten Dateien, sobald der Zeiger das Fenster verlässt.
pub(super) fn drag_payload<S: DragSource>(
    source: &mut S,
    window: &mut Window,
    cx: &mut Context<S>,
) -> Option<ExternalDragPayload> {
    let drag_out = source.drag_out();
    let receiver = drag_out.files.take()?;
    let (files, waited) = match receiver.try_recv() {
        Err(TryRecvError::Empty) => (receiver.recv_timeout(DRAG_WAIT).ok(), true),
        files => (files.ok(), false),
    };
    // Wer schon losgelassen hat, bekäme das Ziehen sonst ohne gedrückte Taste. Das
    // Loslassen wartet dann noch als Ereignis.
    let released = matches!(files, Some(Ok(_))) && !AppState::is_mouse_pressed(cx);
    if released && !waited {
        // Alles war bereit, also gibt es nichts zu melden.
        cx.stop_active_drag(window);
        return None;
    }
    let files = files.filter(|_| !released);
    match files {
        Some(Ok(files)) => {
            AppState::model(cx).update(cx, |model, _| model.dragged_out());
            Some(ExternalDragPayload::Files(FileDragPaths::new(
                files.into_iter().map(|path| (path, false)),
            )))
        }
        // Schon gemeldet.
        Some(Err(())) => None,
        None => {
            drag_out.timed_out.insert(drag_out.number);
            cx.stop_active_drag(window);
            source.show_message(strings::drag_timeout(), cx);
            None
        }
    }
}

/// So breit wird das Namensschild höchstens.
const LABEL_WIDTH: f32 = 240.;

/// Hängt am Zeiger, solange er im eigenen Fenster ist.
struct AtPointer {
    lifted: Rc<Lifted>,
    /// Wo der Zeiger in dieser Ansicht ist.
    pointer: Point<Pixels>,
}

impl AtPointer {
    fn new(lifted: Rc<Lifted>, pointer: Point<Pixels>, cx: &mut Context<Self>) -> AtPointer {
        cx.on_release(|this, cx| {
            for raised in &this.lifted.pictures {
                cx.drop_image(raised.image.clone(), None);
            }
        })
        .detach();
        AtPointer { lifted, pointer }
    }
}

impl Render for AtPointer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Lifted {
            label, pictures, ..
        } = &*self.lifted;
        if self.lifted.is_moving(cx) {
            window.request_animation_frame();
        }
        let elapsed = self.lifted.elapsed(cx);
        // Das gezogene Bild liegt oben, wird also zuletzt gezeichnet.
        let sheets = pictures.iter().enumerate().rev().map(|(index, raised)| {
            let mut pose = raised.track.pose(elapsed);
            pose.bounds = pose.bounds + self.pointer;
            flights::sheet(raised.image.clone(), pose)
                .debug_selector(move || format!("drag-picture-{index}"))
        });
        let place = motion::label(pictures.iter().map(|raised| raised.rest)) + self.pointer;
        let label = div()
            .debug_selector(|| "drag-label".to_string())
            .max_w_full()
            .px_2()
            .py_1()
            .rounded(px(6.))
            .bg(theme::selected(cx))
            .text_color(white())
            .text_sm()
            .truncate()
            .child(label.clone());
        // Ohne feste Breite außen herum bliebe für den Text kein Platz.
        let label = div()
            .absolute()
            .left(place.x)
            .top(place.y)
            .w(px(LABEL_WIDTH))
            .flex()
            .child(label);
        div().children(sheets).child(label)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preparations_go_on_after_a_panic_in_another_one() {
        let preparations = Preparations::default();
        let panicked = std::thread::scope(|scope| {
            let holding = scope.spawn(|| {
                let _newest = lock(&preparations.newest);
                let _writing = lock(&preparations.writing);
                panic!("gewollt");
            });
            holding.join().is_err()
        });
        assert!(panicked);
        let number = preparations.begin("a");
        assert!(preparations.is_newest("a", number));
        drop(preparations.write());
    }
}
