//! Titik masuk Notch Tail. Isi setiap folder dijelaskan di baris pertama `mod.rs`-nya.

mod app;
mod components;
mod features;
mod notch;
mod settings;
mod strings;
mod utils;

use objc2::runtime::ProtocolObject;
use objc2::{MainThreadMarker, sel};
use objc2_app_kit::NSApplication;
use objc2_foundation::{
    NSActivityOptions, NSProcessInfo, NSRunLoop, NSRunLoopCommonModes, NSTimer, ns_string,
};

use app::{Controller, TICK_SECONDS, main_menu};

fn main() {
    let mtm = MainThreadMarker::new().expect("main thread");
    let app = NSApplication::sharedApplication(mtm);
    let controller = Controller::new(mtm);
    app.setDelegate(Some(ProtocolObject::from_ref(&*controller)));
    app.setMainMenu(Some(&main_menu(mtm)));

    // Tanpa ini App Nap bisa memperlambat timer, karena aplikasi ini selalu di background.
    let _activity = NSProcessInfo::processInfo().beginActivityWithOptions_reason(
        NSActivityOptions::UserInitiatedAllowingIdleSystemSleep,
        ns_string!("Sinkronisasi lirik"),
    );
    // SAFETY: `tick:` ada di Controller dan menerima NSTimer.
    let timer = unsafe {
        NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(
            TICK_SECONDS,
            &controller,
            sel!(tick:),
            None,
            true,
        )
    };
    // Mode common: tetap jalan saat menu terbuka.
    unsafe { NSRunLoop::currentRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes) };
    app.run();
}
