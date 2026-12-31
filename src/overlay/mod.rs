//! Auswahl auf dem Standbild: pro Monitor ein Fenster über allem.
//!
//! Während GPUI ein Ereignis an ein Fenster zustellt, ist dieses Fenster aus der
//! App-Liste entnommen und lässt sich nicht schließen. Deshalb schließt hier
//! nichts aus einem Ereignis heraus: Alle Wege melden ihr Ergebnis nur an die
//! `Session`, und allein `drive`, eine eigene Aufgabe, schließt die Fenster.

mod preview;
mod selection;
mod view;

use std::cell::{Cell, RefCell};
use std::pin::pin;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use futures::channel::oneshot;
use futures::future::{Either, select};
use gpui::{
    AnyView, AnyWindowHandle, App, AppContext as _, AsyncApp, DisplayChanges, DisplayEvent,
    DisplayId, Entity, PlatformDisplay, RenderImage, Subscription, Task, Window, WindowBounds,
    WindowKind, WindowOptions,
};
use image::{Frame, RgbaImage};

use crate::capture::{CaptureError, Frozen, FrozenDisplay, Selection};
use crate::platform;
use crate::settings::Settings;

#[doc(hidden)]
pub use crate::platform::{WindowPlacement, window_placement};
pub use preview::{PreviewLoader, preview_loader};
pub use selection::{OverlayMode, SelectionState, WindowPart};

use preview::Previews;
use view::{OverlayView, to_point};

/// Wechselt die Tastatur von einem Overlay zum nächsten, hat sie kurz keins.
const ACTIVATION_GRACE: Duration = Duration::from_millis(100);

/// Zeigt das Standbild und wartet auf die Auswahl. Der Task endet immer: mit
/// einer Auswahl, mit `Cancelled` bei Esc, Rechtsklick, getrenntem oder in der
/// Größe geändertem Monitor, Wechsel zu einer anderen App und von außen
/// geschlossenem Fenster, oder mit einem Fehler, wenn sich die Auswahl nicht
/// öffnen ließ. Wird er verworfen, schließen die Fenster ebenfalls.
///
/// `previews` liefert im Fenstermodus das Bild des Fensters unter dem Mauszeiger,
/// das dann vollständig vorn erscheint. Es ist nur Anzeige: Langsame oder
/// gescheiterte Bilder halten die Auswahl nicht auf.
pub fn run_overlay(
    frozen: Frozen,
    mode: OverlayMode,
    settings: &Settings,
    previews: PreviewLoader,
    cx: &mut App,
) -> Task<(Frozen, Result<Selection, CaptureError>)> {
    if frozen.displays.is_empty() {
        let err = CaptureError::Overlay("das Standbild hat keinen Monitor".into());
        return Task::ready((frozen, Err(err)));
    }
    for shown in &frozen.displays {
        if let Err(err) = find_display(shown.info.id, cx) {
            return Task::ready((frozen, Err(err)));
        }
    }

    let (session, outcome) = Session::new();
    let state = cx.new(|_| {
        SelectionState::new(
            mode,
            frozen.displays.iter().map(|d| d.info).collect(),
            frozen.windows.clone(),
        )
    });
    let overlay = Overlay {
        displays: frozen.displays.clone(),
        dim: settings.dim,
        crosshair: settings.crosshair,
        previews: track_previews(previews, &state, cx),
        state,
        _subscriptions: watch(&frozen, &session, cx),
        session,
    };
    let (result_tx, result_rx) = oneshot::channel();
    // Losgelöst, damit das Aufräumen auch dann läuft, wenn der Task unten verworfen wird.
    cx.spawn(async move |cx| drive(overlay, outcome, result_tx, cx).await)
        .detach();
    cx.spawn(async move |_| {
        let selection = result_rx.await.unwrap_or_else(|_| {
            Err(CaptureError::Overlay(
                "die Overlay-Aufgabe endete ohne Ergebnis".into(),
            ))
        });
        (frozen, selection)
    })
}

/// Verbindet die Fenster mit `drive`: das erste gemeldete Ergebnis zählt.
struct Session {
    outcome: RefCell<Option<oneshot::Sender<Selection>>>,
    /// Jedes erzeugte Fenster, eingetragen noch während es entsteht.
    windows: RefCell<Vec<AnyWindowHandle>>,
    /// Ob schon einmal ein Overlay die Tastatur hatte. Vorher sagt ein fehlendes
    /// aktives Fenster nichts aus.
    was_active: Cell<bool>,
}

impl Session {
    fn new() -> (Rc<Session>, oneshot::Receiver<Selection>) {
        let (tx, rx) = oneshot::channel();
        let session = Session {
            outcome: RefCell::new(Some(tx)),
            windows: RefCell::new(Vec::new()),
            was_active: Cell::new(false),
        };
        (Rc::new(session), rx)
    }

    /// Meldet das Ergebnis. Aus jedem Ereignis heraus erlaubt, schließt selbst nichts.
    fn end(&self, selection: Selection) {
        if let Some(outcome) = self.outcome.borrow_mut().take() {
            // Scheitert nur, wenn `drive` schon beim Schließen ist.
            outcome.send(selection).ok();
        }
    }

    /// Bricht mit einer Meldung ab. Ist das Ergebnis schon da, passiert nichts.
    fn cancel(&self, reason: &str) {
        if self.is_pending() {
            eprintln!("Auswahl abgebrochen: {reason}");
            self.end(Selection::Cancelled);
        }
    }

    fn is_pending(&self) -> bool {
        self.outcome.borrow().is_some()
    }

    fn owns(&self, id: gpui::WindowId) -> bool {
        self.windows.borrow().iter().any(|w| w.window_id() == id)
    }

    /// Nur aus einer eigenen Aufgabe aufrufen, wie `close_windows`.
    fn has_active_window(&self, cx: &mut App) -> bool {
        let windows = self.windows.borrow().clone();
        windows.into_iter().any(|handle| {
            handle
                .update(cx, |_, window, _| window.is_window_active())
                .unwrap_or_else(|err| {
                    eprintln!("Overlay-Fenster nicht abfragbar: {err:#}");
                    false
                })
        })
    }
}

struct Overlay {
    displays: Vec<FrozenDisplay>,
    dim: bool,
    crosshair: bool,
    state: Entity<SelectionState>,
    previews: Entity<Previews>,
    session: Rc<Session>,
    _subscriptions: [Subscription; 3],
}

fn track_previews(
    loader: PreviewLoader,
    state: &Entity<SelectionState>,
    cx: &mut App,
) -> Entity<Previews> {
    cx.new(|cx| {
        cx.observe(state, |previews: &mut Previews, state, cx| {
            let hovered = state.read(cx).hovered_window();
            previews.hover(hovered, cx);
        })
        .detach();
        Previews::new(loader)
    })
}

/// Abbruch durch Esc, einen getrennten oder geänderten Monitor oder ein von außen geschlossenes Fenster.
fn watch(frozen: &Frozen, session: &Rc<Session>, cx: &mut App) -> [Subscription; 3] {
    let shown: Vec<DisplayId> = frozen
        .displays
        .iter()
        .map(|d| DisplayId::new(u64::from(d.info.id)))
        .collect();
    let on_display = session.clone();
    let on_closed = session.clone();
    let on_key = session.clone();
    [
        cx.observe_displays(move |event, _| {
            if let Some(reason) = display_reason(event, &shown) {
                on_display.cancel(reason);
            }
        }),
        cx.on_window_closed(move |_, id| {
            if on_closed.owns(id) {
                on_closed.cancel("ein Overlay-Fenster wurde von außen geschlossen");
            }
        }),
        // App-weit, damit Esc unabhängig davon wirkt, welches Fenster den Fokus hat.
        cx.intercept_keystrokes(move |event, _, cx| {
            if event.keystroke.key == "escape" {
                cx.stop_propagation();
                on_key.end(Selection::Cancelled);
            }
        }),
    ]
}

/// Warum `event` die Auswahl beendet, falls es einen der Monitore `shown` betrifft.
fn display_reason(event: DisplayEvent, shown: &[DisplayId]) -> Option<&'static str> {
    match event {
        DisplayEvent::Removed(id) if shown.contains(&id) => Some("ein Monitor wurde getrennt"),
        // GPUI meldet hier nur eine neue Größe: Der Ursprung ist auf macOS immer 0/0.
        DisplayEvent::Changed { id, changes }
            if shown.contains(&id) && changes.contains(DisplayChanges::BOUNDS) =>
        {
            Some("die Auflösung eines Monitors hat sich geändert")
        }
        _ => None,
    }
}

/// Reagiert darauf, dass ein Overlay die Tastatur bekommt oder verliert. Hat sie
/// nach `ACTIVATION_GRACE` keins mehr, käme Esc nicht mehr an und das Overlay
/// läge ohne Ausweg über allem, deshalb endet die Auswahl.
fn activation_changed(session: &Rc<Session>, active: bool, cx: &App) {
    if active {
        session.was_active.set(true);
        return;
    }
    if !session.was_active.get() || !session.is_pending() {
        return;
    }
    let session = session.clone();
    cx.spawn(async move |cx| {
        cx.background_executor().timer(ACTIVATION_GRACE).await;
        if session.is_pending() && !cx.update(|cx| session.has_active_window(cx)) {
            session.cancel("kein Overlay ist mehr aktiv");
        }
    })
    .detach();
}

/// Öffnet die Fenster, wartet auf das Ergebnis und schließt sie wieder.
async fn drive(
    overlay: Overlay,
    outcome: oneshot::Receiver<Selection>,
    mut result: oneshot::Sender<Result<Selection, CaptureError>>,
    cx: &mut AsyncApp,
) {
    let selection = {
        let ended = async {
            match select(outcome, result.cancellation()).await {
                Either::Left((Ok(selection), _)) => selection,
                // Der Aufrufer hat den Task verworfen.
                Either::Left((Err(_), _)) | Either::Right(_) => Selection::Cancelled,
            }
        };
        match select(pin!(ended), pin!(open_windows(&overlay, cx))).await {
            Either::Left((selection, _)) => Ok(selection),
            Either::Right((Ok(()), ended)) => Ok(ended.await),
            Either::Right((Err(err), _)) => Err(err),
        }
    };
    close_windows(&overlay.session, &overlay.previews, cx);
    // Scheitert nur, wenn der Aufrufer den Task verworfen hat.
    result.send(selection).ok();
}

async fn open_windows(overlay: &Overlay, cx: &AsyncApp) -> Result<(), CaptureError> {
    // Alle Umwandlungen zugleich, abseits des Haupt-Threads.
    let images: Vec<Task<Arc<RenderImage>>> = overlay
        .displays
        .iter()
        .map(|shown| {
            let image = shown.image.clone();
            cx.background_executor()
                .spawn(async move { render_image(RgbaImage::clone(&image)) })
        })
        .collect();
    for (shown, image) in overlay.displays.iter().zip(images) {
        let id = shown.info.id;
        let image = image.await;
        let view = OverlayView {
            display: id,
            image: Some(image),
            dim: overlay.dim,
            crosshair: overlay.crosshair,
            state: overlay.state.clone(),
            previews: overlay.previews.clone(),
            session: overlay.session.clone(),
        };
        let opening = cx.update(|cx| {
            // Ohne diese Prüfung fiele GPUI still auf den Hauptmonitor zurück.
            let options = window_options(find_display(id, cx)?.as_ref());
            Ok::<_, CaptureError>(
                cx.open_window(options, move |window, cx| build(view, window, cx)),
            )
        })?;
        let window = opening.await.map_err(|err| {
            CaptureError::Overlay(format!("Fenster auf Monitor {id} nicht geöffnet: {err:#}"))
        })?;
        show(window.into(), id, cx);
    }
    Ok(())
}

/// Zeigt das noch unsichtbare Fenster genau über dem Monitor. Nur aus einer eigenen
/// Aufgabe aufrufen, wie `close_windows`.
fn show(window: AnyWindowHandle, display: u32, cx: &AsyncApp) {
    let native = cx.update(|cx| {
        window
            .update(cx, |_, window, _| platform::cover_window(window))
            .unwrap_or_else(|err| Err(format!("{err:#}")))
    });
    // Außerhalb von `update`, denn AppKit meldet die neue Lage sofort an GPUI.
    let problems = match native {
        Ok(native) => native.cover_screen(display),
        Err(err) => {
            // Verschoben ist besser als unsichtbar: Sonst käme auch Esc nie an.
            let shown = cx.update(|cx| window.update(cx, |_, window, _| window.activate_window()));
            if let Err(err) = shown {
                eprintln!("Overlay auf Monitor {display} nicht gezeigt: {err:#}");
            }
            vec![format!("liegt womöglich unter der Menüleiste: {err}")]
        }
    };
    for problem in problems {
        eprintln!("Das Overlay auf Monitor {display} {problem}");
    }
}

fn window_options(display: &dyn PlatformDisplay) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(display.bounds())),
        display_id: Some(display.id()),
        titlebar: None,
        kind: WindowKind::PopUp,
        // Erst `show` zeigt es: Vorher muss die Titelleiste weg, sonst schiebt AppKit
        // es beim Anzeigen unter die Menüleiste.
        show: false,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        // Nur ein Overlay kann aktiv sein, die anderen sollen genauso flüssig sein.
        inactive_frame_interval: None,
        ..Default::default()
    }
}

fn build(view: OverlayView, window: &mut Window, cx: &mut App) -> Entity<OverlayView> {
    view.session
        .windows
        .borrow_mut()
        .push(window.window_handle());
    // Fadenkreuz und Hervorhebung sind schon vor der ersten Mausbewegung richtig.
    let pointer = to_point(window.mouse_position());
    view.state.update(cx, |state, cx| {
        state.mouse_move(view.display, pointer);
        cx.notify();
    });
    cx.new(|cx| {
        cx.observe(&view.state, |_, _, cx| cx.notify()).detach();
        cx.observe(&view.previews, |_, _, cx| cx.notify()).detach();
        cx.observe_window_activation(window, |view: &mut OverlayView, window, cx| {
            activation_changed(&view.session, window.is_window_active(), cx);
        })
        .detach();
        view
    })
}

/// Schließt alle noch offenen Overlays. Nur aus einer eigenen Aufgabe aufrufen,
/// nie aus einem Fenster-Ereignis.
fn close_windows(session: &Session, previews: &Entity<Previews>, cx: &AsyncApp) {
    let windows = session.windows.take();
    cx.update(|cx| {
        let previews = previews.update(cx, |previews, _| previews.close());
        let open = cx.windows();
        for handle in windows {
            // Von außen geschlossen: nichts mehr zu tun.
            if !open.contains(&handle) {
                continue;
            }
            let closed = handle.update(cx, |root, window, cx| {
                window.remove_window();
                release_images(root, &previews, window, cx);
            });
            if let Err(err) = closed {
                eprintln!("Overlay-Fenster nicht geschlossen: {err:#}");
            }
        }
    });
}

/// Gibt die Texturen des Standbilds und der Fensterbilder sofort frei, statt sie
/// bis zum Abbau des nativen Fensters zu halten. `drop_image` entfernt nur Bilder,
/// die im letzten Frame nicht vorkamen, deshalb vorher einmal ohne sie zeichnen.
/// `previews` muss dafür schon geschlossen sein.
fn release_images(root: AnyView, previews: &[Arc<RenderImage>], window: &mut Window, cx: &mut App) {
    let Ok(view) = root.downcast::<OverlayView>() else {
        eprintln!("Overlay-Fenster hat einen unerwarteten Inhalt");
        return;
    };
    let still = view.update(cx, |view, _| view.image.take());
    window.draw(cx).clear(cx);
    for image in still.iter().chain(previews) {
        if let Err(err) = window.drop_image(image.clone()) {
            eprintln!("Textur nicht freigegeben: {err:#}");
        }
    }
}

fn find_display(id: u32, cx: &App) -> Result<Rc<dyn PlatformDisplay>, CaptureError> {
    cx.find_display(DisplayId::new(u64::from(id)))
        .ok_or(CaptureError::DisplayGone)
}

/// GPUI erwartet BGRA, Aufnahmen sind RGBA.
fn render_image(mut image: RgbaImage) -> Arc<RenderImage> {
    for pixel in image.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![Frame::new(image)]))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use futures::FutureExt as _;
    use gpui::{
        Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px,
    };
    use image::Rgba;

    use super::*;
    use crate::capture::{DisplayInfo, WindowInfo};
    use crate::geometry::RectF;

    /// Der Monitor, den die GPUI-Testplattform von sich aus hat.
    const FIRST: u32 = 1;
    const SECOND: u32 = 2;
    const GONE: u32 = 3;

    /// Für Tests, in denen kein Fensterbild ankommen soll.
    fn no_previews() -> PreviewLoader {
        Arc::new(|_| futures::future::pending().boxed())
    }

    fn frozen(ids: &[u32]) -> Frozen {
        let displays = ids
            .iter()
            .enumerate()
            .map(|(i, id)| FrozenDisplay {
                info: DisplayInfo {
                    id: *id,
                    frame: RectF {
                        x: 1920. * i as f64,
                        y: 0.,
                        w: 1920.,
                        h: 1080.,
                    },
                    scale: 1.0,
                },
                image: Arc::new(RgbaImage::from_pixel(8, 8, Rgba([1, 2, 3, 255]))),
            })
            .collect();
        let windows = vec![WindowInfo {
            id: 7,
            frame: RectF {
                x: 100.,
                y: 100.,
                w: 200.,
                h: 200.,
            },
            app_name: "App".into(),
            title: None,
        }];
        Frozen { displays, windows }
    }

    type Outcome = (Frozen, Result<Selection, CaptureError>);

    fn start(ids: &[u32], mode: OverlayMode, cx: &mut TestAppContext) -> Task<Outcome> {
        let frozen = frozen(ids);
        let task =
            cx.update(|cx| run_overlay(frozen, mode, &Settings::default(), no_previews(), cx));
        cx.run_until_parked();
        task
    }

    /// Zwei Monitore, zwei offene Overlays.
    fn start_two(mode: OverlayMode, cx: &mut TestAppContext) -> Task<Outcome> {
        cx.simulate_display_added(DisplayId::new(u64::from(SECOND)), None);
        let task = start(&[FIRST, SECOND], mode, cx);
        assert_eq!(cx.windows().len(), 2);
        task
    }

    /// Das Ergebnis, das jetzt vorliegen muss. Prüft auch, dass nichts offen blieb.
    fn finished(task: Task<Outcome>, cx: &mut TestAppContext) -> Selection {
        ended(task, cx).unwrap()
    }

    fn ended(task: Task<Outcome>, cx: &mut TestAppContext) -> Result<Selection, CaptureError> {
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 0, "ein Overlay ist noch offen");
        task.now_or_never().expect("der Task hängt").1
    }

    fn at(x: f32, y: f32) -> Point<Pixels> {
        point(px(x), px(y))
    }

    #[gpui::test]
    fn escape_in_any_overlay_closes_all(cx: &mut TestAppContext) {
        cx.simulate_display_added(DisplayId::new(u64::from(SECOND)), None);
        for index in 0..2 {
            let task = start(&[FIRST, SECOND], OverlayMode::Region, cx);
            assert_eq!(cx.windows().len(), 2);
            let window = cx.windows()[index];
            cx.simulate_keystrokes(window, "escape");
            assert_eq!(finished(task, cx), Selection::Cancelled);
        }
    }

    #[gpui::test]
    fn finished_drag_closes_all_and_returns_region(cx: &mut TestAppContext) {
        let task = start_two(OverlayMode::Region, cx);
        let mut window = VisualTestContext::from_window(cx.windows()[0], cx);
        window.simulate_mouse_down(at(50., 40.), MouseButton::Left, Modifiers::none());
        // Außerhalb des Fensters, wie macOS es beim Ziehen meldet.
        window.simulate_mouse_move(at(-10., 20.), MouseButton::Left, Modifiers::none());
        assert_eq!(cx.windows().len(), 2);
        window.simulate_mouse_up(at(-10., 20.), MouseButton::Left, Modifiers::none());
        assert_eq!(
            finished(task, cx),
            Selection::Region {
                display: FIRST,
                rect: RectF {
                    x: 0.,
                    y: 20.,
                    w: 50.,
                    h: 20.
                }
            }
        );
    }

    #[gpui::test]
    fn click_without_drag_keeps_overlay_open(cx: &mut TestAppContext) {
        let task = start_two(OverlayMode::Region, cx);
        let mut window = VisualTestContext::from_window(cx.windows()[0], cx);
        window.simulate_click(at(50., 40.), Modifiers::none());
        assert_eq!(cx.windows().len(), 2);
        window.simulate_keystrokes("escape");
        assert_eq!(finished(task, cx), Selection::Cancelled);
    }

    #[gpui::test]
    fn click_selects_window(cx: &mut TestAppContext) {
        let task = start_two(OverlayMode::Window, cx);
        let mut window = VisualTestContext::from_window(cx.windows()[0], cx);
        window.simulate_click(at(150., 150.), Modifiers::none());
        assert!(matches!(finished(task, cx), Selection::Window(w) if w.id == 7));
    }

    #[gpui::test]
    fn right_click_mid_drag_cancels(cx: &mut TestAppContext) {
        let task = start_two(OverlayMode::Region, cx);
        let mut window = VisualTestContext::from_window(cx.windows()[1], cx);
        window.simulate_mouse_down(at(50., 40.), MouseButton::Left, Modifiers::none());
        window.simulate_mouse_move(at(150., 140.), MouseButton::Left, Modifiers::none());
        window.simulate_mouse_down(at(150., 140.), MouseButton::Right, Modifiers::none());
        assert_eq!(finished(task, cx), Selection::Cancelled);
    }

    #[gpui::test]
    fn disconnected_display_cancels(cx: &mut TestAppContext) {
        let task = start_two(OverlayMode::Region, cx);
        cx.simulate_display_removed(DisplayId::new(u64::from(SECOND)));
        assert_eq!(finished(task, cx), Selection::Cancelled);
    }

    #[gpui::test]
    fn overlay_closed_from_outside_cancels(cx: &mut TestAppContext) {
        let task = start_two(OverlayMode::Region, cx);
        cx.windows()[0]
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
        assert_eq!(finished(task, cx), Selection::Cancelled);
    }

    fn activate(window: AnyWindowHandle, cx: &mut TestAppContext) {
        window
            .update(cx, |_, window, _| window.activate_window())
            .unwrap();
        cx.run_until_parked();
    }

    fn deactivate(window: AnyWindowHandle, cx: &mut TestAppContext) {
        VisualTestContext::from_window(window, cx).deactivate_window();
    }

    /// Länger als jede Schonfrist.
    fn wait(cx: &mut TestAppContext) {
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
    }

    /// Die Testplattform hat keine nativen Fenster, wie bei einem Fehler im Betrieb.
    #[gpui::test]
    fn overlay_without_native_window_is_still_shown(cx: &mut TestAppContext) {
        let task = start(&[FIRST], OverlayMode::Region, cx);
        let window = cx.windows()[0];
        let active = window
            .update(cx, |_, window, _| window.is_window_active())
            .unwrap();
        assert!(active);
        cx.simulate_keystrokes(window, "escape");
        assert_eq!(finished(task, cx), Selection::Cancelled);
    }

    #[gpui::test]
    fn losing_activation_of_all_overlays_cancels(cx: &mut TestAppContext) {
        let task = start_two(OverlayMode::Region, cx);
        let window = cx.windows()[1];
        activate(window, cx);
        deactivate(window, cx);
        wait(cx);
        assert_eq!(finished(task, cx), Selection::Cancelled);
    }

    #[gpui::test]
    fn activation_moving_between_overlays_keeps_waiting(cx: &mut TestAppContext) {
        let task = start_two(OverlayMode::Region, cx);
        let (first, second) = (cx.windows()[0], cx.windows()[1]);
        activate(first, cx);
        activate(second, cx);
        wait(cx);
        assert_eq!(cx.windows().len(), 2);

        // Mit einer Lücke, in der kein Overlay aktiv ist.
        deactivate(second, cx);
        activate(first, cx);
        wait(cx);
        assert_eq!(cx.windows().len(), 2);

        // Danach zählt der Verlust weiterhin.
        deactivate(first, cx);
        wait(cx);
        assert_eq!(finished(task, cx), Selection::Cancelled);
    }

    /// Direkt aufgerufen, weil die Testplattform keinen Verlust ohne vorherige
    /// Aktivierung meldet.
    #[gpui::test]
    fn losing_activation_counts_only_after_having_it(cx: &mut TestAppContext) {
        let (session, mut outcome) = Session::new();
        cx.update(|cx| activation_changed(&session, false, cx));
        wait(cx);
        assert_eq!(outcome.try_recv(), Ok(None));

        cx.update(|cx| {
            activation_changed(&session, true, cx);
            activation_changed(&session, false, cx);
        });
        wait(cx);
        assert_eq!(outcome.try_recv(), Ok(Some(Selection::Cancelled)));
    }

    #[gpui::test]
    fn display_change_without_new_bounds_keeps_waiting(cx: &mut TestAppContext) {
        let task = start_two(OverlayMode::Region, cx);
        cx.simulate_display_refresh_interval_change(
            DisplayId::new(u64::from(SECOND)),
            Some(Duration::from_millis(8)),
        );
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 2);
        let window = cx.windows()[0];
        cx.simulate_keystrokes(window, "escape");
        assert_eq!(finished(task, cx), Selection::Cancelled);
    }

    /// Die Testplattform kann die Maße eines Monitors nicht ändern, deshalb ohne Fenster.
    #[test]
    fn only_new_bounds_of_a_shown_display_end_the_selection() {
        let shown = [DisplayId::new(1), DisplayId::new(2)];
        let changed = |id, changes| {
            let id = DisplayId::new(id);
            display_reason(DisplayEvent::Changed { id, changes }, &shown).is_some()
        };
        assert!(changed(2, DisplayChanges::BOUNDS));
        assert!(changed(2, DisplayChanges::all()));
        assert!(!changed(2, DisplayChanges::REFRESH_INTERVAL));
        assert!(!changed(3, DisplayChanges::BOUNDS));
        assert!(display_reason(DisplayEvent::Added(DisplayId::new(3)), &shown).is_none());
        assert!(display_reason(DisplayEvent::Removed(DisplayId::new(3)), &shown).is_none());
    }

    #[gpui::test]
    fn dropped_task_closes_overlays(cx: &mut TestAppContext) {
        let task = start_two(OverlayMode::Region, cx);
        drop(task);
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 0);
    }

    #[gpui::test]
    fn task_dropped_before_windows_open_leaves_none(cx: &mut TestAppContext) {
        let frozen = frozen(&[FIRST]);
        drop(cx.update(|cx| {
            run_overlay(
                frozen,
                OverlayMode::Region,
                &Settings::default(),
                no_previews(),
                cx,
            )
        }));
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 0);
    }

    #[gpui::test]
    fn no_displays_fails_at_once(cx: &mut TestAppContext) {
        let task = cx.update(|cx| {
            run_overlay(
                frozen(&[]),
                OverlayMode::Region,
                &Settings::default(),
                no_previews(),
                cx,
            )
        });
        let (_, result) = task.now_or_never().expect("nicht sofort fertig");
        assert!(
            matches!(result, Err(CaptureError::Overlay(_))),
            "{result:?}"
        );
    }

    #[gpui::test]
    fn unknown_display_is_a_failure(cx: &mut TestAppContext) {
        let task = start(&[FIRST, GONE], OverlayMode::Region, cx);
        let result = ended(task, cx);
        assert!(
            matches!(result, Err(CaptureError::DisplayGone)),
            "{result:?}"
        );
    }

    /// Das zweite Fenster lässt sich nicht öffnen, das erste ist schon da.
    #[gpui::test]
    fn failed_window_closes_those_already_open_and_is_a_failure(cx: &mut TestAppContext) {
        let (session, outcome) = Session::new();
        let (result_tx, result_rx) = oneshot::channel();
        let closed = Rc::new(Cell::new(0));
        cx.update(|cx| {
            let frozen = frozen(&[FIRST, GONE]);
            let displays = frozen.displays.iter().map(|d| d.info).collect();
            let state = cx.new(|_| SelectionState::new(OverlayMode::Region, displays, Vec::new()));
            let overlay = Overlay {
                previews: track_previews(no_previews(), &state, cx),
                state,
                _subscriptions: watch(&frozen, &session, cx),
                displays: frozen.displays,
                dim: true,
                crosshair: true,
                session: session.clone(),
            };
            let closed = closed.clone();
            cx.on_window_closed(move |_, _| closed.set(closed.get() + 1))
                .detach();
            cx.spawn(async move |cx| drive(overlay, outcome, result_tx, cx).await)
                .detach();
        });
        cx.run_until_parked();
        assert_eq!(closed.get(), 1, "das erste Fenster war nie offen");
        assert_eq!(cx.windows().len(), 0);
        let result = result_rx.now_or_never().unwrap().unwrap();
        assert!(
            matches!(result, Err(CaptureError::DisplayGone)),
            "{result:?}"
        );
    }

    #[gpui::test]
    fn closing_releases_the_texture(cx: &mut TestAppContext) {
        let task = start(&[FIRST], OverlayMode::Region, cx);
        let window = cx.windows()[0];
        window
            .update(cx, |root, window, cx| {
                let view = root.clone().downcast::<OverlayView>().unwrap();
                let image = view.read(cx).image.clone().unwrap();
                assert!(window.has_image_atlas_entry(&image));
                release_images(root, &[], window, cx);
                assert!(!window.has_image_atlas_entry(&image));
            })
            .unwrap();
        drop(task);
    }

    /// Fensterbilder, deren Ankunft der Test bestimmt.
    #[derive(Clone, Default)]
    struct FakeLoader(Arc<Mutex<Vec<Request>>>);

    type Request = (
        u32,
        Option<oneshot::Sender<Result<RgbaImage, CaptureError>>>,
    );

    impl FakeLoader {
        fn loader(&self) -> PreviewLoader {
            let requests = self.0.clone();
            Arc::new(move |id| {
                let (tx, rx) = oneshot::channel();
                requests.lock().unwrap().push((id, Some(tx)));
                async move { rx.await.expect("der Test hat die Antwort verworfen") }.boxed()
            })
        }

        /// Alle bisher angefragten Fenster.
        fn requested(&self) -> Vec<u32> {
            self.0.lock().unwrap().iter().map(|(id, _)| *id).collect()
        }

        /// Beantwortet die jüngste Anfrage. `false`, wenn niemand mehr wartet.
        fn answer(&self, image: Result<RgbaImage, CaptureError>, cx: &TestAppContext) -> bool {
            let tx = self.0.lock().unwrap().last_mut().unwrap().1.take().unwrap();
            let received = tx.send(image).is_ok();
            cx.run_until_parked();
            received
        }
    }

    fn picture() -> RgbaImage {
        RgbaImage::from_pixel(4, 4, Rgba([9, 9, 9, 255]))
    }

    /// 7 liegt vorn und verdeckt 8 zum Teil, ab 20 folgen `more` Fenster in einer Reihe.
    fn overlapping(more: u32) -> Vec<WindowInfo> {
        let window = |id, x, y, w, h| WindowInfo {
            id,
            frame: RectF { x, y, w, h },
            app_name: "App".into(),
            title: None,
        };
        let row = (0..more).map(|i| window(20 + i, 100. * f64::from(i), 700., 90., 90.));
        [
            window(7, 100., 100., 200., 200.),
            window(8, 200., 200., 400., 400.),
        ]
        .into_iter()
        .chain(row)
        .collect()
    }

    /// Ein Overlay im Fenstermodus auf dem ersten Monitor.
    struct Hovering {
        task: Task<Outcome>,
        loader: FakeLoader,
        window: VisualTestContext,
    }

    impl Hovering {
        fn start(more: u32, mode: OverlayMode, cx: &mut TestAppContext) -> Hovering {
            let loader = FakeLoader::default();
            let mut frozen = frozen(&[FIRST]);
            frozen.windows = overlapping(more);
            let previews = loader.loader();
            let task =
                cx.update(|cx| run_overlay(frozen, mode, &Settings::default(), previews, cx));
            cx.run_until_parked();
            let window = VisualTestContext::from_window(cx.windows()[0], cx);
            Hovering {
                task,
                loader,
                window,
            }
        }

        fn move_to(&mut self, x: f32, y: f32) {
            self.window
                .simulate_mouse_move(at(x, y), None, Modifiers::none());
        }

        /// Bewegt die Maus und lässt sie ruhen.
        fn rest_at(&mut self, x: f32, y: f32) {
            self.move_to(x, y);
            wait(&mut self.window);
        }

        fn previews(&mut self) -> Entity<Previews> {
            self.window.update(|window, cx| {
                let root = window.root::<OverlayView>().unwrap().unwrap();
                root.read(cx).previews.clone()
            })
        }

        fn image(&mut self, id: u32) -> Option<Arc<RenderImage>> {
            let previews = self.previews();
            self.window
                .update(|_, cx| previews.read(cx).image(id).cloned())
        }

        /// Ob das Bild im Fenster gezeichnet wurde und seine Textur noch da ist.
        fn has_texture(&mut self, image: &Arc<RenderImage>) -> bool {
            self.window
                .update(|window, _| window.has_image_atlas_entry(image))
        }
    }

    #[gpui::test]
    fn hovered_window_is_requested_once_and_shown(cx: &mut TestAppContext) {
        let mut o = Hovering::start(0, OverlayMode::Window, cx);
        o.move_to(400., 400.);
        assert_eq!(o.loader.requested(), [] as [u32; 0]);
        o.rest_at(410., 400.);
        assert_eq!(o.loader.requested(), [8]);
        assert!(o.loader.answer(Ok(picture()), cx));
        let image = o.image(8).expect("kein Bild");
        assert!(o.has_texture(&image));

        o.rest_at(420., 400.);
        o.rest_at(900., 20.);
        o.rest_at(400., 400.);
        assert_eq!(o.loader.requested(), [8]);
    }

    #[gpui::test]
    fn window_drawn_in_front_does_not_capture_the_mouse(cx: &mut TestAppContext) {
        let mut o = Hovering::start(0, OverlayMode::Window, cx);
        o.rest_at(400., 400.);
        o.loader.answer(Ok(picture()), cx);
        // Hier überlappen sich beide, in Wirklichkeit liegt 7 vorn.
        o.rest_at(250., 250.);
        assert_eq!(o.loader.requested(), [8, 7]);
        o.window.simulate_click(at(250., 250.), Modifiers::none());
        assert!(matches!(finished(o.task, cx), Selection::Window(w) if w.id == 7));
    }

    #[gpui::test]
    fn crossing_windows_quickly_requests_only_the_last(cx: &mut TestAppContext) {
        let mut o = Hovering::start(3, OverlayMode::Window, cx);
        for x in [50., 150., 250.] {
            o.move_to(x, 750.);
            cx.executor().advance_clock(Duration::from_millis(20));
            cx.run_until_parked();
        }
        wait(cx);
        assert_eq!(o.loader.requested(), [22]);
    }

    #[gpui::test]
    fn one_request_at_a_time_and_outdated_ones_are_skipped(cx: &mut TestAppContext) {
        let mut o = Hovering::start(3, OverlayMode::Window, cx);
        for x in [50., 150., 250.] {
            o.rest_at(x, 750.);
        }
        assert_eq!(o.loader.requested(), [20]);
        o.loader.answer(Ok(picture()), cx);
        assert_eq!(o.loader.requested(), [20, 22]);
    }

    #[gpui::test]
    fn failed_preview_keeps_highlight_and_selection(cx: &mut TestAppContext) {
        let mut o = Hovering::start(0, OverlayMode::Window, cx);
        o.rest_at(400., 400.);
        o.loader.answer(Err(CaptureError::WindowGone), cx);
        assert!(o.image(8).is_none());
        o.rest_at(900., 20.);
        o.rest_at(400., 400.);
        assert_eq!(o.loader.requested(), [8], "noch einmal versucht");
        // Andere Fenster laden weiterhin.
        o.rest_at(150., 150.);
        assert_eq!(o.loader.requested(), [8, 7]);
        o.window.simulate_click(at(400., 400.), Modifiers::none());
        assert!(matches!(finished(o.task, cx), Selection::Window(w) if w.id == 8));
    }

    #[gpui::test]
    fn click_while_the_image_loads_selects_the_window(cx: &mut TestAppContext) {
        let mut o = Hovering::start(0, OverlayMode::Window, cx);
        o.rest_at(400., 400.);
        assert_eq!(o.loader.requested(), [8]);
        o.window.simulate_click(at(400., 400.), Modifiers::none());
        assert!(matches!(finished(o.task, cx), Selection::Window(w) if w.id == 8));
    }

    #[gpui::test]
    fn escape_ends_the_selection_during_a_hanging_request(cx: &mut TestAppContext) {
        let mut o = Hovering::start(0, OverlayMode::Window, cx);
        o.rest_at(400., 400.);
        assert_eq!(o.loader.requested(), [8]);
        o.window.simulate_keystrokes("escape");
        assert_eq!(finished(o.task, cx), Selection::Cancelled);
        assert!(!o.loader.answer(Ok(picture()), cx), "es wartet noch jemand");
    }

    /// Ein blockierender Aufruf lässt sich nicht abbrechen und kann noch liefern.
    #[gpui::test]
    fn late_result_is_discarded(cx: &mut TestAppContext) {
        let mut o = Hovering::start(0, OverlayMode::Window, cx);
        o.rest_at(400., 400.);
        let previews = o.previews();
        o.window.simulate_keystrokes("escape");
        assert_eq!(finished(o.task, cx), Selection::Cancelled);
        previews.update(cx, |previews, cx| {
            previews.loaded(8, Ok(render_image(picture())), cx);
            assert!(previews.image(8).is_none());
            previews.hover(Some(7), cx);
        });
        wait(cx);
        assert_eq!(o.loader.requested(), [8]);
    }

    #[gpui::test]
    fn only_the_last_shown_windows_stay_loaded(cx: &mut TestAppContext) {
        let count = preview::MAX_PREVIEWS as u32 + 1;
        let mut o = Hovering::start(count, OverlayMode::Window, cx);
        let mut images = Vec::new();
        for i in 0..count {
            // Das erste noch einmal zeigen, dann ist das zweite das älteste.
            if i == count - 1 {
                o.rest_at(50., 750.);
            }
            o.rest_at(100. * i as f32 + 50., 750.);
            o.loader.answer(Ok(picture()), cx);
            images.push(o.image(20 + i).expect("kein Bild"));
        }
        for (i, image) in images.iter().enumerate() {
            let kept = i != 1;
            assert_eq!(o.image(20 + i as u32).is_some(), kept, "Fenster {i}");
            assert_eq!(o.has_texture(image), kept, "Textur {i}");
        }
        assert_eq!(o.loader.requested().len(), count as usize);
        o.rest_at(150., 750.);
        assert_eq!(o.loader.requested().last(), Some(&21));
    }

    #[gpui::test]
    fn closing_releases_preview_textures(cx: &mut TestAppContext) {
        let mut o = Hovering::start(0, OverlayMode::Window, cx);
        o.rest_at(400., 400.);
        o.loader.answer(Ok(picture()), cx);
        let image = o.image(8).unwrap();
        assert!(o.has_texture(&image));
        let previews = o.previews();
        o.window.update(|window, cx| {
            let root = window.root::<OverlayView>().unwrap().unwrap();
            let images = previews.update(cx, |previews, _| previews.close());
            release_images(root.into(), &images, window, cx);
        });
        assert!(!o.has_texture(&image));
    }

    #[gpui::test]
    fn region_mode_loads_no_window_images(cx: &mut TestAppContext) {
        let mut o = Hovering::start(0, OverlayMode::Region, cx);
        o.rest_at(400., 400.);
        assert_eq!(o.loader.requested(), [] as [u32; 0]);
    }

    #[test]
    fn render_image_is_bgra() {
        let image = render_image(RgbaImage::from_pixel(1, 1, Rgba([1, 2, 3, 255])));
        assert_eq!(image.as_bytes(0), Some(&[3, 2, 1, 255][..]));
    }
}
