//! Menu klik kanan.

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2_app_kit::NSMenu;
use objc2_foundation::{NSString, ns_string};

/// Menu yang setiap pilihannya berisi judul, action, dan `tag`. Tanpa target, action-nya sampai ke
/// delegate aplikasi, yaitu `Controller`.
pub fn context_menu(mtm: MainThreadMarker, items: &[(&str, Sel, isize)]) -> Retained<NSMenu> {
    let menu = NSMenu::new(mtm);
    for (title, action, tag) in items {
        let title = NSString::from_str(title);
        // SAFETY: Controller punya semua action yang dipakai, dan semuanya menerima NSMenuItem.
        let item = unsafe {
            menu.addItemWithTitle_action_keyEquivalent(&title, Some(*action), ns_string!(""))
        };
        item.setTag(*tag);
    }
    menu
}
