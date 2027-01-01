//! Quick Look von macOS für ein einzelnes Bild, wie mit der Leertaste im Finder.
//!
//! macOS hat pro App nur ein solches Fenster. Wer es füllen darf, sucht es selbst
//! in der Responder-Kette des Hauptfensters. Deshalb hängt sich `Controller` dort ein.

use std::cell::RefCell;
use std::mem::ManuallyDrop;
use std::path::Path;

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use gpui::Window;
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSEvent, NSEventType, NSResponder, NSWindowDelegate};
use objc2_foundation::{NSInteger, NSString, NSURL};
use objc2_quick_look_ui::{
    QLPreviewItem, QLPreviewPanel, QLPreviewPanelDataSource, QLPreviewPanelDelegate,
};

use crate::ui::{Direction, Viewer, strings};

struct ItemIvars {
    url: Retained<NSURL>,
    title: Retained<NSString>,
}

define_class!(
    // SAFETY: `NSObject` stellt keine Bedingungen an Unterklassen, und `Item`
    // implementiert `Drop` nicht.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "RustndragPreviewItem"]
    #[ivars = ItemIvars]
    struct Item;

    // SAFETY: `NSObjectProtocol` hat keine Bedingungen.
    unsafe impl NSObjectProtocol for Item {}

    // SAFETY: Die Signaturen sind die des Protokolls.
    unsafe impl QLPreviewItem for Item {
        #[unsafe(method_id(previewItemURL))]
        fn url(&self) -> Option<Retained<NSURL>> {
            Some(self.ivars().url.clone())
        }

        #[unsafe(method_id(previewItemTitle))]
        fn title(&self) -> Option<Retained<NSString>> {
            Some(self.ivars().title.clone())
        }
    }
);

#[derive(Default)]
struct ControllerIvars {
    item: RefCell<Option<Retained<Item>>>,
    /// Zum zuletzt angemeldeten Fenster.
    arrows: RefCell<Option<UnboundedSender<Direction>>>,
}

define_class!(
    // SAFETY: `NSResponder` stellt keine Bedingungen an Unterklassen, und
    // `Controller` implementiert `Drop` nicht.
    #[unsafe(super(NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "RustndragPreviewController"]
    #[ivars = ControllerIvars]
    struct Controller;

    // SAFETY: Die Signaturen sind die der Kategorie `QLPreviewPanelController`.
    impl Controller {
        #[unsafe(method(acceptsPreviewPanelControl:))]
        fn accepts_control(&self, _: Option<&QLPreviewPanel>) -> bool {
            true
        }

        #[unsafe(method(beginPreviewPanelControl:))]
        fn begin_control(&self, panel: Option<&QLPreviewPanel>) {
            if let Some(panel) = panel {
                // SAFETY: Das Panel fragt gerade diesen Controller, er darf es also
                // einstellen. Es hält ihn nicht fest, aber `QuickLook` gibt ihn nie
                // frei.
                unsafe {
                    panel.setDataSource(Some(ProtocolObject::from_ref(self)));
                    panel.setDelegate(Some(self));
                }
            }
        }

        #[unsafe(method(endPreviewPanelControl:))]
        fn end_control(&self, panel: Option<&QLPreviewPanel>) {
            if let Some(panel) = panel {
                // SAFETY: wie in `begin_control`.
                unsafe {
                    panel.setDataSource(None);
                    panel.setDelegate(None);
                }
            }
        }
    }

    // SAFETY: `NSObjectProtocol` hat keine Bedingungen.
    unsafe impl NSObjectProtocol for Controller {}

    // SAFETY: Die Signaturen sind die des Protokolls.
    unsafe impl QLPreviewPanelDataSource for Controller {
        #[unsafe(method(numberOfPreviewItemsInPreviewPanel:))]
        fn count(&self, _: Option<&QLPreviewPanel>) -> NSInteger {
            NSInteger::from(self.ivars().item.borrow().is_some())
        }

        #[unsafe(method_id(previewPanel:previewItemAtIndex:))]
        fn item(
            &self,
            _: Option<&QLPreviewPanel>,
            _: NSInteger,
        ) -> Option<Retained<ProtocolObject<dyn QLPreviewItem>>> {
            let item = self.ivars().item.borrow().clone();
            item.map(ProtocolObject::from_retained)
        }
    }

    // SAFETY: Die Signaturen sind die des Protokolls.
    unsafe impl NSWindowDelegate for Controller {}

    // SAFETY: Die Signaturen sind die des Protokolls.
    unsafe impl QLPreviewPanelDelegate for Controller {
        #[unsafe(method(previewPanel:handleEvent:))]
        fn handle_event(&self, _: Option<&QLPreviewPanel>, event: Option<&NSEvent>) -> bool {
            let moved = event.and_then(arrow);
            moved.inspect(|&moved| self.send(moved)).is_some()
        }
    }
);

fn arrow(event: &NSEvent) -> Option<Direction> {
    if event.r#type() != NSEventType::KeyDown {
        return None;
    }
    match event.keyCode() {
        123 => Some(Direction::Left),
        124 => Some(Direction::Right),
        125 => Some(Direction::Down),
        126 => Some(Direction::Up),
        _ => None,
    }
}

impl Controller {
    fn send(&self, arrow: Direction) {
        if let Some(arrows) = &*self.ivars().arrows.borrow() {
            // Scheitert nur, wenn das Fenster schon zu ist.
            arrows.unbounded_send(arrow).ok();
        }
    }
}

pub struct QuickLook {
    /// Wird nie freigegeben: Fenster und Panel zeigen darauf, ohne es festzuhalten.
    controller: ManuallyDrop<Retained<Controller>>,
}

impl QuickLook {
    /// `None`, wenn der Aufruf nicht vom Hauptthread kommt.
    pub fn new() -> Option<QuickLook> {
        let controller =
            Controller::alloc(MainThreadMarker::new()?).set_ivars(ControllerIvars::default());
        // SAFETY: `init` von `NSResponder` hat diese Signatur, die Ivars sind gesetzt.
        let controller: Retained<Controller> = unsafe { msg_send![super(controller), init] };
        Some(QuickLook {
            controller: ManuallyDrop::new(controller),
        })
    }

    fn open_panel(&self) -> Option<Retained<QLPreviewPanel>> {
        let mtm = self.controller.mtm();
        // SAFETY: Beide Aufrufe laufen auf dem Hauptthread.
        let panel = unsafe {
            QLPreviewPanel::sharedPreviewPanelExists(mtm)
                .then(|| QLPreviewPanel::sharedPreviewPanel(mtm))
        }??;
        panel.isVisible().then_some(panel)
    }
}

impl Viewer for QuickLook {
    fn attach(&self, window: &Window) -> Result<UnboundedReceiver<Direction>, String> {
        let window = super::native_window(window)?;
        // SAFETY: Die Kette hält ihre Glieder nicht fest. `controller` wird nie
        // freigegeben, und hinter einem Fenster steht in GPUI kein weiteres Glied.
        unsafe {
            self.controller
                .setNextResponder(window.nextResponder().as_deref());
            window.setNextResponder(Some(&self.controller));
        }
        let (sender, receiver) = unbounded();
        *self.controller.ivars().arrows.borrow_mut() = Some(sender);
        Ok(receiver)
    }

    fn is_open(&self) -> bool {
        self.open_panel().is_some()
    }

    fn show(&self, path: &Path, title: &str) -> Result<(), String> {
        let mtm = self.controller.mtm();
        let failed = || strings::preview_not_opened().to_string();
        let url = NSURL::from_file_path(path).ok_or_else(failed)?;
        let item = Item::alloc(mtm).set_ivars(ItemIvars {
            url: url.clone(),
            title: NSString::from_str(title),
        });
        // SAFETY: `init` von `NSObject` hat diese Signatur, die Ivars sind gesetzt.
        let item: Retained<Item> = unsafe { msg_send![super(item), init] };
        let previous = self.controller.ivars().item.replace(Some(item));
        let same_file = previous.is_some_and(|previous| previous.ivars().url == url);
        if let Some(panel) = self.open_panel() {
            // SAFETY: Hauptthread, das Panel gehört `controller`.
            unsafe { panel.reloadData() };
            if same_file {
                // `reloadData` allein erneuert ein Bild nicht, das gleich aussieht.
                // SAFETY: wie oben.
                unsafe { panel.refreshCurrentPreviewItem() };
            }
            return Ok(());
        }
        // SAFETY: Hauptthread.
        let panel = unsafe { QLPreviewPanel::sharedPreviewPanel(mtm) }.ok_or_else(failed)?;
        panel.makeKeyAndOrderFront(None);
        Ok(())
    }

    fn close(&self) {
        if let Some(panel) = self.open_panel() {
            panel.close();
        }
    }
}
