//! Bilder einzelner Fenster für die Auswahl: Das Fenster unter dem Mauszeiger
//! soll vollständig zu sehen sein, auch wenn andere es verdecken. Welches das
//! ist, entscheidet allein der `SelectionState`, nie das, was hier vorn liegt.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use futures::FutureExt as _;
use futures::future::BoxFuture;
use gpui::{Context, RenderImage, Task};
use image::RgbaImage;

use super::render_image;
use crate::capture::{CaptureBackend, CaptureError};

/// Holt das Bild eines Fensters. Läuft im Hintergrund und darf dort blockieren.
pub type PreviewLoader =
    Arc<dyn Fn(u32) -> BoxFuture<'static, Result<RgbaImage, CaptureError>> + Send + Sync>;

/// So lange muss die Maus auf einem Fenster ruhen, bevor sein Bild geholt wird.
pub(super) const REST: Duration = Duration::from_millis(50);
/// So viele Bilder bleiben höchstens geladen.
pub(super) const MAX_PREVIEWS: usize = 8;

/// Fensterbilder aus `backend`, ohne Schatten und Mauszeiger. Die Berechtigung
/// wird vor jedem Bild geprüft, sie kann jederzeit entzogen werden.
pub fn preview_loader(backend: Arc<dyn CaptureBackend>) -> PreviewLoader {
    Arc::new(move |id| {
        let backend = backend.clone();
        async move {
            if !backend.has_permission() {
                return Err(CaptureError::PermissionMissing);
            }
            backend.capture_window(id, false, false)
        }
        .boxed()
    })
}

pub(super) struct Previews {
    /// `None`, sobald das Overlay schließt.
    loader: Option<PreviewLoader>,
    hovered: Option<u32>,
    /// Ob die Maus schon `REST` lang auf `hovered` ruht.
    rested: bool,
    resting: Task<()>,
    /// Die eine laufende Anfrage. Verworfen verfällt ihr Ergebnis.
    loading: Option<Task<()>>,
    /// Zuletzt gezeigtes hinten.
    images: Vec<(u32, Arc<RenderImage>)>,
    /// Werden nicht noch einmal versucht.
    failed: HashSet<u32>,
}

impl Previews {
    pub fn new(loader: PreviewLoader) -> Previews {
        Previews {
            loader: Some(loader),
            hovered: None,
            rested: false,
            resting: Task::ready(()),
            loading: None,
            images: Vec::new(),
            failed: HashSet::new(),
        }
    }

    pub fn image(&self, id: u32) -> Option<&Arc<RenderImage>> {
        self.images
            .iter()
            .find(|(loaded, _)| *loaded == id)
            .map(|(_, image)| image)
    }

    /// Das Fenster unter dem Mauszeiger, nach jeder Bewegung.
    pub fn hover(&mut self, id: Option<u32>, cx: &mut Context<Self>) {
        if self.loader.is_none() || self.hovered == id {
            return;
        }
        self.hovered = id;
        self.rested = false;
        self.resting = Task::ready(());
        let Some(id) = id else { return };
        if let Some(index) = self.images.iter().position(|(loaded, _)| *loaded == id) {
            let shown = self.images.remove(index);
            self.images.push(shown);
        } else {
            self.resting = cx.spawn(async move |this, cx| {
                cx.background_executor().timer(REST).await;
                // Scheitert nur, wenn das Overlay schon weg ist.
                this.update(cx, |this, cx| {
                    this.rested = true;
                    this.load_next(cx);
                })
                .ok();
            });
        }
    }

    /// Holt das Bild des Fensters, auf dem die Maus jetzt ruht, falls es fehlt und
    /// nichts anderes lädt. Fenster, die sie verlassen hat, kommen nie an die Reihe.
    fn load_next(&mut self, cx: &mut Context<Self>) {
        let (Some(loader), Some(id)) = (&self.loader, self.hovered) else {
            return;
        };
        if !self.rested
            || self.loading.is_some()
            || self.failed.contains(&id)
            || self.image(id).is_some()
        {
            return;
        }
        let loader = loader.clone();
        let image = cx
            .background_executor()
            .spawn(async move { loader(id).await.map(render_image) });
        self.loading = Some(cx.spawn(async move |this, cx| {
            let image = image.await;
            // Scheitert nur, wenn das Overlay schon weg ist.
            this.update(cx, |this, cx| this.loaded(id, image, cx)).ok();
        }));
    }

    pub fn loaded(
        &mut self,
        id: u32,
        image: Result<Arc<RenderImage>, CaptureError>,
        cx: &mut Context<Self>,
    ) {
        if self.loader.is_none() {
            return;
        }
        self.loading = None;
        match image {
            Ok(image) => {
                self.images.push((id, image));
                if self.images.len() > MAX_PREVIEWS {
                    self.evict(cx);
                }
                cx.notify();
            }
            Err(err) => {
                eprintln!("Vorschau von Fenster {id} nicht geladen: {err}");
                self.failed.insert(id);
            }
        }
        self.load_next(cx);
    }

    /// Gibt das am längsten nicht gezeigte Bild frei, nie das unter dem Mauszeiger.
    fn evict(&mut self, cx: &mut Context<Self>) {
        let hovered = self.hovered;
        if let Some(index) = self.images.iter().position(|(id, _)| Some(*id) != hovered) {
            let (_, image) = self.images.remove(index);
            // Ist es noch im letzten Frame, entfernt GPUI es nach dem nächsten.
            cx.drop_image(image, None);
        }
    }

    /// Beendet das Laden und gibt die Bilder heraus, damit ihre Texturen frei werden.
    pub fn close(&mut self) -> Vec<Arc<RenderImage>> {
        self.loader = None;
        self.resting = Task::ready(());
        self.loading = None;
        self.images.drain(..).map(|(_, image)| image).collect()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;
    use crate::capture::{DisplayInfo, WindowInfo};

    struct FakeBackend {
        permission: AtomicBool,
        /// (Fenster, Mauszeiger, Schatten)
        captured: Mutex<Vec<(u32, bool, bool)>>,
    }

    impl CaptureBackend for FakeBackend {
        fn has_permission(&self) -> bool {
            self.permission.load(Ordering::SeqCst)
        }
        fn request_permission(&self) {
            panic!("fragt nach der Berechtigung");
        }
        fn displays(&self) -> Result<Vec<DisplayInfo>, CaptureError> {
            unreachable!()
        }
        fn display_under_cursor(&self) -> Result<u32, CaptureError> {
            unreachable!()
        }
        fn capture_display(&self, _: u32, _: bool) -> Result<RgbaImage, CaptureError> {
            unreachable!()
        }
        fn windows(&self) -> Result<Vec<WindowInfo>, CaptureError> {
            unreachable!()
        }
        fn capture_window(
            &self,
            id: u32,
            show_cursor: bool,
            shadow: bool,
        ) -> Result<RgbaImage, CaptureError> {
            self.captured
                .lock()
                .unwrap()
                .push((id, show_cursor, shadow));
            Ok(RgbaImage::new(2, 2))
        }
    }

    #[test]
    fn loader_checks_permission_before_each_request() {
        let backend = Arc::new(FakeBackend {
            permission: AtomicBool::new(true),
            captured: Mutex::default(),
        });
        let load = preview_loader(backend.clone());
        let now = |id| load(id).now_or_never().unwrap();
        assert!(now(7).is_ok());
        backend.permission.store(false, Ordering::SeqCst);
        assert!(matches!(now(8), Err(CaptureError::PermissionMissing)));
        assert_eq!(*backend.captured.lock().unwrap(), [(7, false, false)]);
    }
}
