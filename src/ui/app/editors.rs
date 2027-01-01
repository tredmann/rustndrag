//! Editor-Fenster: höchstens eines je Aufnahme.

use gpui::{
    AnyWindowHandle, App, AppContext as _, Bounds, DisplayId, Pixels, TitlebarOptions, WeakEntity,
    WindowBounds, WindowId, WindowOptions, point, px, size,
};
use gpui_component::Root;

use super::{AppState, WindowSlot};
use crate::ui::editor::EditorWindow;
use crate::ui::strings;

/// So viele Punkte liegt ein weiterer Editor rechts unter dem vorigen.
const CASCADE: Pixels = px(24.);

pub(super) struct Editor {
    /// Die Aufnahme.
    id: String,
    window: WindowSlot,
    view: WeakEntity<EditorWindow>,
    /// Monitor und Lage beim Öffnen.
    opened_at: (Option<DisplayId>, Bounds<Pixels>),
}

impl AppState {
    /// Holt den Editor dieser Aufnahme nach vorn und öffnet ihn, falls er zu ist.
    /// Gibt es die Aufnahme nicht, wird sie gerade gelöscht oder die App beendet,
    /// passiert nichts.
    pub fn show_editor(id: &str, cx: &mut App) {
        let id = id.to_string();
        // Während eines Fenster-Ereignisses fehlt das Fenster in der App-Liste.
        cx.defer(move |cx| {
            let model = AppState::model(cx);
            let model = model.read(cx);
            if model.is_deleting(&id) || model.jobs().is_closed() {
                return;
            }
            let Some(entry) = model.entry(&id) else {
                return;
            };
            let name = entry.meta.name.clone();
            match AppState::editor(&id, cx).map(|editor| &editor.window) {
                Some(WindowSlot::Opening) => return,
                Some(WindowSlot::Open(handle)) => {
                    let handle = *handle;
                    match handle.update(cx, |_, window, _| window.activate_window()) {
                        Ok(()) => return cx.activate(true),
                        Err(err) => eprintln!("Fenster nicht erreichbar: {err:#}"),
                    }
                    AppState::forget_editor(handle.window_id(), cx);
                }
                Some(WindowSlot::Closed) | None => {}
            }
            let opened_at = AppState::next_editor_place(cx);
            cx.global_mut::<AppState>().editors.push(Editor {
                id: id.clone(),
                window: WindowSlot::Opening,
                view: WeakEntity::new_invalid(),
                opened_at,
            });
            let options = window_options(name, opened_at);
            let opening = cx.open_window(options, {
                let id = id.clone();
                move |window, cx| {
                    let view = cx.new(|cx| EditorWindow::new(&id, window, cx));
                    if let Some(editor) = AppState::editor(&id, cx) {
                        editor.view = view.downgrade();
                    }
                    cx.new(|cx| Root::new(view, window, cx))
                }
            });
            cx.spawn(async move |cx| {
                let opened = opening.await;
                cx.update(|cx| AppState::editor_opened(&id, opened.map(Into::into), cx));
            })
            .detach();
        });
    }

    /// In der Mitte oder versetzt zum zuletzt geöffneten Editor, auf dessen Monitor.
    fn next_editor_place(cx: &mut App) -> (Option<DisplayId>, Bounds<Pixels>) {
        let last = cx.global::<AppState>().editors.last().map(|editor| {
            let handle = match editor.window {
                WindowSlot::Open(handle) => Some(handle),
                WindowSlot::Opening | WindowSlot::Closed => None,
            };
            (handle, editor.opened_at)
        });
        let previous = last.map(|(handle, opened_at)| {
            let now = handle.and_then(|handle| {
                let place = handle.update(cx, |_, window, cx| {
                    let display = window.display(cx).map(|display| display.id());
                    (display, window.window_bounds().get_bounds())
                });
                // Scheitert nur, wenn es gerade zugeht.
                place.ok()
            });
            now.unwrap_or(opened_at)
        });
        let display = previous.and_then(|(display, _)| display);
        let centered = Bounds::centered(display, size(px(1100.), px(760.)), cx);
        let Some((_, previous)) = previous else {
            return (None, centered);
        };
        let origin = previous.origin + point(CASCADE, CASCADE);
        let mut place = Bounds { origin, ..centered };
        let screen = display
            .and_then(|id| cx.find_display(id))
            .or_else(|| cx.primary_display());
        // Am Rand geht es an der gegenüberliegenden Seite weiter.
        if let Some(screen) = screen.map(|screen| screen.visible_bounds()) {
            if place.right() > screen.right() {
                place.origin.x = screen.left();
            }
            if place.bottom() > screen.bottom() {
                place.origin.y = screen.top();
            }
        }
        (display, place)
    }

    fn editor_opened(id: &str, opened: anyhow::Result<AnyWindowHandle>, cx: &mut App) {
        match opened {
            Ok(handle) => {
                if let Some(editor) = AppState::editor(id, cx) {
                    editor.window = WindowSlot::Open(handle);
                }
                if cx.windows().contains(&handle) {
                    cx.activate(true);
                } else {
                    // Die Aufnahme wurde inzwischen gelöscht. `window_closed` kannte
                    // das Fenster da noch nicht.
                    AppState::window_closed(handle.window_id(), cx);
                }
            }
            Err(err) => {
                eprintln!("Fenster nicht geöffnet: {err:#}");
                let state = cx.global_mut::<AppState>();
                state.editors.retain(|editor| editor.id != id);
                AppState::report(strings::editor_not_opened(), cx);
                AppState::show_library(cx);
            }
        }
    }

    fn editor<'a>(id: &str, cx: &'a mut App) -> Option<&'a mut Editor> {
        let editors = &mut cx.global_mut::<AppState>().editors;
        editors.iter_mut().find(|editor| editor.id == id)
    }

    /// `false`, wenn zu diesem Fenster kein Editor gehört.
    pub(super) fn forget_editor(window: WindowId, cx: &mut App) -> bool {
        let editors = &mut cx.global_mut::<AppState>().editors;
        let open = editors.len();
        editors.retain(|editor| !editor.window.is(window));
        editors.len() < open
    }

    /// Übernimmt alles Offene in den Editoren dieser Aufnahmen, bevor die Library sie
    /// weitergibt. Sonst ginge hinaus, was im Editor schon wie entfernt aussieht.
    pub(in crate::ui) fn finish_input_of(ids: &[String], cx: &mut App) {
        let editors = &cx.global::<AppState>().editors;
        let open: Vec<_> = editors
            .iter()
            .filter(|editor| ids.contains(&editor.id))
            .filter_map(|editor| editor.view.upgrade())
            .collect();
        // Ohne Umweg über das Fenster, denn gerade kann eines an der Reihe sein.
        for view in open {
            view.update(cx, |view, cx| view.finish_input(cx));
        }
    }

    /// Übernimmt offene Eingaben aller Editoren.
    pub(super) fn commit_editors(cx: &mut App) {
        let editors = &cx.global::<AppState>().editors;
        let open: Vec<_> = editors
            .iter()
            .filter_map(|editor| match editor.window {
                WindowSlot::Open(handle) => Some((handle, editor.view.upgrade()?)),
                WindowSlot::Opening | WindowSlot::Closed => None,
            })
            .collect();
        for (handle, view) in open {
            let committed = handle.update(cx, |_, _, cx| {
                view.update(cx, |view, cx| view.commit(cx));
            });
            if let Err(err) = committed {
                eprintln!("Editor-Fenster nicht erreichbar: {err:#}");
            }
        }
    }
}

fn window_options(
    name: String,
    (display_id, bounds): (Option<DisplayId>, Bounds<Pixels>),
) -> WindowOptions {
    WindowOptions {
        display_id,
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(640.), px(420.))),
        titlebar: Some(TitlebarOptions {
            title: Some(name.into()),
            ..Default::default()
        }),
        ..Default::default()
    }
}
