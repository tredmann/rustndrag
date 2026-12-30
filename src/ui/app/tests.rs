use futures::FutureExt as _;
use gpui::TestAppContext;
use image::RgbaImage;

use super::*;
use crate::capture::{DisplayInfo, WindowInfo};
use crate::geometry::RectF;

pub(super) struct OneDisplay;

impl CaptureBackend for OneDisplay {
    fn has_permission(&self) -> bool {
        true
    }
    fn request_permission(&self) {}
    fn displays(&self) -> Result<Vec<DisplayInfo>, CaptureError> {
        let frame = RectF {
            x: 0.,
            y: 0.,
            w: 1920.,
            h: 1080.,
        };
        Ok(vec![DisplayInfo {
            id: 1,
            frame,
            scale: 1.,
        }])
    }
    fn display_under_cursor(&self) -> Result<u32, CaptureError> {
        Ok(1)
    }
    fn capture_display(&self, _: u32, _: bool) -> Result<RgbaImage, CaptureError> {
        Ok(RgbaImage::new(1920, 1080))
    }
    fn windows(&self) -> Result<Vec<WindowInfo>, CaptureError> {
        Ok(Vec::new())
    }
    fn capture_window(&self, _: u32, _: bool, _: bool) -> Result<RgbaImage, CaptureError> {
        Err(CaptureError::WindowGone)
    }
}

/// Das Standbild dauert länger als `QUIT_WAIT`: Es kommt erst, wenn das Beenden
/// schon aufgegeben hat und Neues wieder erlaubt ist.
#[gpui::test]
fn capture_overtaken_by_a_quit_opens_no_overlay(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().to_path_buf()).unwrap();
    let backend = Arc::new(OneDisplay);
    let flow = Arc::new(CaptureFlow::new(backend.clone(), store));
    let jobs = Jobs::default();
    let job = jobs.start(Job::Capture).unwrap();
    jobs.close();
    jobs.reopen();
    let captured = cx.spawn({
        let (flow, previews) = (flow.clone(), preview_loader(backend));
        async move |mut cx| {
            let settings = Settings::default();
            capture(flow, CaptureMode::Region, settings, previews, &job, &mut cx).await
        }
    });
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 0);
    assert!(captured.now_or_never().unwrap().unwrap().is_empty());
    let next = flow.begin(&Settings::default()).unwrap();
    assert!(next.is_some(), "die Aufnahme läuft noch immer");
}
