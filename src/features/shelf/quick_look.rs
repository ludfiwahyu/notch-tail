//! Pratinjau file lewat Quick Look.

use std::cell::RefCell;
use std::path::PathBuf;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::NSApplication;
use objc2_foundation::{NSObject, NSObjectProtocol, NSURL};
use objc2_quick_look_ui::{QLPreviewItem, QLPreviewPanel, QLPreviewPanelDataSource};

use crate::features::shelf::file_url;

define_class!(
    // SAFETY: NSObject boleh di-subclass, dan QuickLook tidak mengimplementasikan Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = RefCell<Vec<Retained<NSURL>>>]
    pub struct QuickLook;

    unsafe impl NSObjectProtocol for QuickLook {}

    unsafe impl QLPreviewPanelDataSource for QuickLook {
        #[unsafe(method(numberOfPreviewItemsInPreviewPanel:))]
        fn count(&self, _panel: Option<&QLPreviewPanel>) -> isize {
            self.ivars().borrow().len() as isize
        }

        #[unsafe(method_id(previewPanel:previewItemAtIndex:))]
        fn item(
            &self,
            _panel: Option<&QLPreviewPanel>,
            index: isize,
        ) -> Option<Retained<ProtocolObject<dyn QLPreviewItem>>> {
            let urls = self.ivars().borrow();
            let url = urls.get(index as usize).cloned();
            url.map(ProtocolObject::from_retained)
        }
    }
);

impl QuickLook {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(RefCell::default());
        // SAFETY: signature init milik NSObject.
        unsafe { msg_send![super(this), init] }
    }

    pub fn show(&self, paths: &[PathBuf]) {
        let mtm = self.mtm();
        self.ivars()
            .replace(paths.iter().map(|path| file_url(path)).collect());
        // SAFETY: dipanggil di main thread, dan sumber datanya hidup selama aplikasi berjalan.
        unsafe {
            let Some(panel) = QLPreviewPanel::sharedPreviewPanel(mtm) else {
                return;
            };
            panel.setDataSource(Some(ProtocolObject::from_ref(self)));
            panel.reloadData();
            // Lihat `Preferences::open`.
            #[expect(deprecated)]
            NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
            panel.makeKeyAndOrderFront(None);
        }
    }
}
