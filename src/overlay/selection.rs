//! Zustand der Auswahl, frei von GPUI. Punkte kommen und gehen relativ zur
//! linken oberen Ecke eines Monitors, intern wird global gerechnet.

use crate::capture::{DisplayInfo, Selection, WindowInfo};
use crate::geometry::{MIN_SELECTION, PointF, RectF, global_to_display, selection_to_pixels};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayMode {
    Region,
    Window,
}

/// Was beim Drücken der Maustaste begonnen hat.
#[derive(Debug, Clone, Copy)]
enum Press {
    /// Aufziehen ab `start` (relativ zu `display`).
    Region {
        display: DisplayInfo,
        start: PointF,
    },
    Window {
        id: u32,
    },
}

/// Lage eines Fensters auf einem Monitor, relativ zu dessen linker oberer Ecke.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowPart {
    pub id: u32,
    /// Das ganze Fenster, auch jenseits des Monitors.
    pub frame: RectF,
    /// Der Teil auf dem Monitor.
    pub visible: RectF,
}

#[derive(Debug)]
pub struct SelectionState {
    mode: OverlayMode,
    displays: Vec<DisplayInfo>,
    /// Vorderstes zuerst.
    windows: Vec<WindowInfo>,
    /// Mauszeiger, global.
    pointer: Option<PointF>,
    press: Option<Press>,
}

impl SelectionState {
    pub fn new(
        mode: OverlayMode,
        displays: Vec<DisplayInfo>,
        windows: Vec<WindowInfo>,
    ) -> SelectionState {
        SelectionState {
            mode,
            displays,
            windows,
            pointer: None,
            press: None,
        }
    }

    pub fn mouse_down(&mut self, display: u32, p: PointF) {
        self.mouse_move(display, p);
        self.press = match self.mode {
            OverlayMode::Region => self.display(display).map(|display| Press::Region {
                display,
                start: clamp_to(p, &display),
            }),
            OverlayMode::Window => self
                .window_under_pointer()
                .map(|window| Press::Window { id: window.id }),
        };
    }

    pub fn mouse_move(&mut self, display: u32, p: PointF) {
        if let Some(display) = self.display(display) {
            self.pointer = Some(PointF {
                x: display.frame.x + p.x,
                y: display.frame.y + p.y,
            });
        }
    }

    /// Beendet das Drücken an der zuletzt gemeldeten Stelle. `None` heißt weiter
    /// warten: ein Klick ohne Aufziehen, kein Fenster, oder ein anderes als
    /// beim Drücken.
    pub fn mouse_up(&mut self) -> Option<Selection> {
        let region = self.region();
        match self.press.take()? {
            Press::Region { .. } => region
                .filter(|(_, rect)| rect.w >= MIN_SELECTION && rect.h >= MIN_SELECTION)
                .map(|(display, rect)| Selection::Region {
                    display: display.id,
                    rect,
                }),
            Press::Window { id } => self
                .window_under_pointer()
                .filter(|window| window.id == id)
                .cloned()
                .map(Selection::Window),
        }
    }

    pub fn cancel(&mut self) -> Selection {
        self.press = None;
        Selection::Cancelled
    }

    /// Der helle Teil auf `display`: die Auswahl oder das Fenster unter dem Mauszeiger.
    pub fn highlight(&self, display: u32) -> Option<RectF> {
        match self.mode {
            OverlayMode::Region => self
                .region()
                .filter(|(start, rect)| start.id == display && rect.w > 0. && rect.h > 0.)
                .map(|(_, rect)| rect),
            OverlayMode::Window => self.window_part(display).map(|part| part.visible),
        }
    }

    /// Das Fenster unter dem Mauszeiger, im Fenstermodus.
    pub fn hovered_window(&self) -> Option<u32> {
        (self.mode == OverlayMode::Window)
            .then(|| self.window_under_pointer())
            .flatten()
            .map(|window| window.id)
    }

    /// Wo das Fenster unter dem Mauszeiger auf `display` liegt. `None`, wenn es
    /// dort nicht hinreicht.
    pub fn window_part(&self, display: u32) -> Option<WindowPart> {
        let id = self.hovered_window()?;
        let window = self.window_under_pointer()?.frame;
        let frame = self.display(display)?.frame;
        let local = |rect: RectF| {
            let origin = global_to_display(
                PointF {
                    x: rect.x,
                    y: rect.y,
                },
                frame,
            );
            RectF {
                x: origin.x,
                y: origin.y,
                ..rect
            }
        };
        Some(WindowPart {
            id,
            frame: local(window),
            visible: local(window.intersect(&frame)?),
        })
    }

    /// Maße der Auswahl in Pixeln, sobald sie groß genug für eine Aufnahme ist.
    pub fn size_label(&self) -> Option<String> {
        let (display, rect) = self.region()?;
        let scale = f64::from(display.scale);
        let size = (display.frame.w, display.frame.h);
        let image = (
            (size.0 * scale).round() as u32,
            (size.1 * scale).round() as u32,
        );
        let pixels = selection_to_pixels(rect, size, image)?;
        Some(format!("{} × {}", pixels.w, pixels.h))
    }

    /// Die Ecke der Auswahl am Mauszeiger, wenn auf `display` aufgezogen wird.
    pub fn drag_point(&self, display: u32) -> Option<PointF> {
        match self.press? {
            Press::Region { display: start, .. } if start.id == display => Some(clamp_to(
                global_to_display(self.pointer?, start.frame),
                &start,
            )),
            _ => None,
        }
    }

    /// Mitte des Fadenkreuzes, nur auf dem Monitor unter dem Mauszeiger.
    pub fn crosshair(&self, display: u32) -> Option<PointF> {
        let frame = self.display(display)?.frame;
        let pointer = self.pointer.filter(|p| frame.contains(*p))?;
        (self.mode == OverlayMode::Region).then(|| global_to_display(pointer, frame))
    }

    /// Die aufgezogene Auswahl, auf den Startmonitor begrenzt.
    fn region(&self) -> Option<(DisplayInfo, RectF)> {
        let Press::Region { display, start } = self.press? else {
            return None;
        };
        let end = self.drag_point(display.id)?;
        Some((display, RectF::from_corners(start, end)))
    }

    fn window_under_pointer(&self) -> Option<&WindowInfo> {
        let pointer = self.pointer?;
        self.windows.iter().find(|w| w.frame.contains(pointer))
    }

    fn display(&self, id: u32) -> Option<DisplayInfo> {
        self.displays.iter().find(|d| d.id == id).copied()
    }
}

fn clamp_to(p: PointF, display: &DisplayInfo) -> PointF {
    PointF {
        x: p.x.clamp(0., display.frame.w),
        y: p.y.clamp(0., display.frame.h),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: u32 = 2;
    const MAIN: u32 = 1;

    fn p(x: f64, y: f64) -> PointF {
        PointF { x, y }
    }

    fn rect(x: f64, y: f64, w: f64, h: f64) -> RectF {
        RectF { x, y, w, h }
    }

    /// Hauptmonitor mit Faktor 2, links darüber ein zweiter mit negativem Ursprung.
    fn displays() -> Vec<DisplayInfo> {
        vec![
            DisplayInfo {
                id: MAIN,
                frame: rect(0., 0., 1000., 800.),
                scale: 2.0,
            },
            DisplayInfo {
                id: LEFT,
                frame: rect(-1920., -200., 1920., 1080.),
                scale: 1.0,
            },
        ]
    }

    fn window(id: u32, frame: RectF) -> WindowInfo {
        WindowInfo {
            id,
            frame,
            app_name: format!("App {id}"),
            title: None,
        }
    }

    fn region_state() -> SelectionState {
        SelectionState::new(OverlayMode::Region, displays(), Vec::new())
    }

    fn window_state(windows: Vec<WindowInfo>) -> SelectionState {
        SelectionState::new(OverlayMode::Window, displays(), windows)
    }

    #[test]
    fn drag_in_any_direction_selects() {
        let mut state = region_state();
        state.mouse_down(MAIN, p(50., 40.));
        state.mouse_move(MAIN, p(10., 20.));
        assert_eq!(state.highlight(MAIN), Some(rect(10., 20., 40., 20.)));
        assert_eq!(state.highlight(LEFT), None);
        assert_eq!(
            state.mouse_up(),
            Some(Selection::Region {
                display: MAIN,
                rect: rect(10., 20., 40., 20.)
            })
        );
    }

    #[test]
    fn drag_stays_on_start_display() {
        let mut state = region_state();
        state.mouse_down(MAIN, p(100., 60.));
        state.mouse_move(MAIN, p(-300., -20.));
        assert_eq!(
            state.mouse_up(),
            Some(Selection::Region {
                display: MAIN,
                rect: rect(0., 0., 100., 60.)
            })
        );

        state.mouse_down(MAIN, p(900., 700.));
        state.mouse_move(MAIN, p(5000., 5000.));
        assert_eq!(
            state.mouse_up(),
            Some(Selection::Region {
                display: MAIN,
                rect: rect(900., 700., 100., 100.)
            })
        );
    }

    #[test]
    fn drag_reported_by_other_display_stays_on_start_display() {
        let mut state = region_state();
        state.mouse_down(MAIN, p(100., 60.));
        // Global (-20, 30), also links neben dem Hauptmonitor.
        state.mouse_move(LEFT, p(1900., 230.));
        assert_eq!(
            state.mouse_up(),
            Some(Selection::Region {
                display: MAIN,
                rect: rect(0., 30., 100., 30.)
            })
        );
    }

    #[test]
    fn label_shows_pixels() {
        let mut state = region_state();
        assert_eq!(state.size_label(), None);
        state.mouse_down(MAIN, p(10., 10.));
        state.mouse_move(MAIN, p(110., 60.));
        assert_eq!(state.size_label().as_deref(), Some("200 × 100"));
    }

    #[test]
    fn label_sits_at_the_pointer_on_the_start_display() {
        let mut state = region_state();
        state.mouse_move(MAIN, p(10., 10.));
        assert_eq!(state.drag_point(MAIN), None);
        state.mouse_down(MAIN, p(10., 10.));
        state.mouse_move(MAIN, p(-5., 60.));
        assert_eq!(state.drag_point(MAIN), Some(p(0., 60.)));
        assert_eq!(state.drag_point(LEFT), None);
    }

    #[test]
    fn frontmost_window_wins() {
        let mut state = window_state(vec![
            window(7, rect(100., 100., 200., 200.)),
            window(8, rect(50., 50., 600., 600.)),
        ]);
        state.mouse_move(MAIN, p(150., 150.));
        assert_eq!(state.highlight(MAIN), Some(rect(100., 100., 200., 200.)));
        state.mouse_move(MAIN, p(60., 60.));
        assert_eq!(state.highlight(MAIN), Some(rect(50., 50., 600., 600.)));
    }

    #[test]
    fn window_across_displays_is_clipped_for_highlight() {
        let mut state = window_state(vec![window(7, rect(-100., 50., 300., 200.))]);
        state.mouse_move(MAIN, p(20., 60.));
        assert_eq!(state.highlight(MAIN), Some(rect(0., 50., 200., 200.)));
        assert_eq!(state.highlight(LEFT), Some(rect(1820., 250., 100., 200.)));
        // Das Fensterbild liegt auf jedem Monitor am ganzen Rahmen an.
        assert_eq!(
            state.window_part(LEFT),
            Some(WindowPart {
                id: 7,
                frame: rect(1820., 250., 300., 200.),
                visible: rect(1820., 250., 100., 200.),
            })
        );
        assert_eq!(
            state.window_part(MAIN),
            Some(WindowPart {
                id: 7,
                frame: rect(-100., 50., 300., 200.),
                visible: rect(0., 50., 200., 200.),
            })
        );
    }

    #[test]
    fn click_on_desktop_in_window_mode_keeps_waiting() {
        let mut state = window_state(vec![window(7, rect(100., 100., 200., 200.))]);
        state.mouse_down(MAIN, p(10., 10.));
        assert_eq!(state.mouse_up(), None);
        // Danach geht ein Klick auf ein Fenster weiterhin.
        state.mouse_down(MAIN, p(150., 150.));
        assert_eq!(
            state.mouse_up(),
            Some(Selection::Window(window(7, rect(100., 100., 200., 200.))))
        );
    }

    #[test]
    fn press_and_release_on_different_windows_select_nothing() {
        let mut state = window_state(vec![
            window(7, rect(0., 0., 100., 100.)),
            window(8, rect(200., 0., 100., 100.)),
        ]);
        state.mouse_down(MAIN, p(50., 50.));
        state.mouse_move(MAIN, p(250., 50.));
        assert_eq!(state.mouse_up(), None);

        // Vom Schreibtisch auf ein Fenster gezogen zählt ebenfalls nicht.
        state.mouse_down(MAIN, p(150., 50.));
        state.mouse_move(MAIN, p(250., 50.));
        assert_eq!(state.mouse_up(), None);

        // Zurück auf dem gedrückten Fenster losgelassen zählt.
        state.mouse_down(MAIN, p(50., 50.));
        state.mouse_move(MAIN, p(250., 50.));
        state.mouse_move(MAIN, p(60., 60.));
        assert!(matches!(state.mouse_up(), Some(Selection::Window(w)) if w.id == 7));
    }

    #[test]
    fn window_on_display_with_negative_origin_is_found() {
        let target = window(9, rect(-1900., -150., 400., 300.));
        let mut state = window_state(vec![target.clone()]);
        // Derselbe lokale Punkt auf dem Hauptmonitor trifft nichts.
        state.mouse_move(MAIN, p(30., 60.));
        assert_eq!(state.highlight(LEFT), None);
        state.mouse_down(LEFT, p(30., 60.));
        assert_eq!(state.highlight(LEFT), Some(rect(20., 50., 400., 300.)));
        assert_eq!(state.highlight(MAIN), None);
        assert_eq!(state.mouse_up(), Some(Selection::Window(target)));
    }

    #[test]
    fn click_without_drag_keeps_waiting() {
        let mut state = region_state();
        state.mouse_down(MAIN, p(50., 40.));
        assert_eq!(state.mouse_up(), None);
        // Ein Zittern unterhalb der Mindestgröße gilt noch als Klick.
        state.mouse_down(MAIN, p(50., 40.));
        state.mouse_move(MAIN, p(52., 41.));
        assert_eq!(state.size_label(), None);
        assert_eq!(state.mouse_up(), None);
        assert_eq!(state.highlight(MAIN), None);

        state.mouse_down(MAIN, p(50., 40.));
        state.mouse_move(MAIN, p(60., 60.));
        assert!(state.mouse_up().is_some());
    }

    #[test]
    fn cancel_mid_drag() {
        let mut state = region_state();
        state.mouse_down(MAIN, p(50., 40.));
        state.mouse_move(MAIN, p(150., 140.));
        assert!(state.highlight(MAIN).is_some());
        assert_eq!(state.cancel(), Selection::Cancelled);
        assert_eq!(state.highlight(MAIN), None);
        assert_eq!(state.mouse_up(), None);
    }

    #[test]
    fn crosshair_only_under_the_mouse_and_only_for_regions() {
        let mut state = region_state();
        assert_eq!(state.crosshair(MAIN), None);
        state.mouse_move(LEFT, p(5., 6.));
        assert_eq!(state.crosshair(LEFT), Some(p(5., 6.)));
        assert_eq!(state.crosshair(MAIN), None);
        // Beim Ziehen meldet das Startfenster auch Punkte außerhalb.
        state.mouse_move(MAIN, p(-20., 30.));
        assert_eq!(state.crosshair(MAIN), None);
        assert_eq!(state.crosshair(LEFT), Some(p(1900., 230.)));

        let mut state = window_state(Vec::new());
        state.mouse_move(MAIN, p(5., 6.));
        assert_eq!(state.crosshair(MAIN), None);
    }
}
