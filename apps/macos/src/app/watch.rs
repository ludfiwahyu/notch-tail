//! Mengikuti keadaan Mac: layar kunci, pintasan, tombol media, layar penuh, dan permainan.

use std::time::Instant;

use objc2::{DefinedClass, MainThreadOnly, sel};
use objc2_foundation::{
    NSDistributedNotificationCenter, NSNotificationSuspensionBehavior, NSString,
};

use super::{Controller, FULLSCREEN_INTERVAL, KEYS_INTERVAL, UNLOCK_DELAY};
use crate::features::hud::media_keys::{self, MediaKeys};
use crate::notch::displays;
use crate::settings::shortcuts;
use crate::settings::{Front, Fullscreen, Settings, ShortcutAction};
use crate::utils::games;
use notch_tail_core::features::music::sync;

impl Controller {
    pub(super) fn watch_lock_screen(&self) {
        let center = NSDistributedNotificationCenter::defaultCenter();
        for (name, action) in [
            ("com.apple.screenIsLocked", sel!(screenLocked:)),
            ("com.apple.screenIsUnlocked", sel!(screenUnlocked:)),
        ] {
            // SAFETY: kedua action ada di Controller, yang hidup selama aplikasi ini berjalan.
            unsafe {
                center.addObserver_selector_name_object_suspensionBehavior(
                    self,
                    action,
                    Some(&NSString::from_str(name)),
                    None,
                    NSNotificationSuspensionBehavior::DeliverImmediately,
                );
            }
        }
    }

    pub(super) fn follow_lock_screen(&self, now: Instant) {
        let ivars = self.ivars();
        let unlocked = ivars.unlocked_at.get();
        if unlocked.is_none_or(|at| now - at < UNLOCK_DELAY) {
            return;
        }
        ivars.unlocked_at.take();
        if !ivars.on_lock_screen.replace(false) {
            return;
        }
        if let Some(Some(lock_screen)) = ivars.lock_screen.get() {
            for notch in &*ivars.notches.borrow() {
                lock_screen.remove(notch.window_number());
                notch.return_to_desktop();
            }
        }
    }

    pub(super) fn follow_shortcuts(&self) {
        for action in shortcuts::take() {
            match action {
                ShortcutAction::Peek => self.notch().toggle_peek(),
                ShortcutAction::Open => self.notch().toggle_open(),
            }
        }
    }

    /// Menampilkan volume atau kecerahan yang diubah lewat keyboard. Mengembalikan `true` bila
    /// izinnya baru diberikan atau dicabut.
    pub(super) fn follow_keys(&self, now: Instant) -> bool {
        let ivars = self.ivars();
        let settings = ivars.settings.borrow();
        let mut keys = ivars.keys.borrow_mut();
        if !settings.hud {
            keys.take();
            ivars.keys_checked_at.take();
            return false;
        }
        let checked = ivars.keys_checked_at.get();
        let mut changed = false;
        if checked.is_none_or(|at| now - at >= KEYS_INTERVAL) {
            ivars.keys_checked_at.set(Some(now));
            let had = keys.is_some();
            if !had {
                *keys = MediaKeys::start();
            } else if !media_keys::is_permitted(false) {
                keys.take();
            }
            changed = keys.is_some() != had;
        }
        if let Some(keys) = &*keys {
            keys.set_option(settings.option_key);
            if let Some((kind, level)) = keys.take() {
                for notch in &*ivars.notches.borrow() {
                    notch.show_level(kind, level);
                }
            }
        }
        changed
    }

    pub(super) fn follow_fullscreen(&self, now: Instant) {
        let ivars = self.ivars();
        let checked = ivars.fullscreen_checked_at.get();
        if checked.is_some_and(|at| now - at < FULLSCREEN_INTERVAL) {
            return;
        }
        ivars.fullscreen_checked_at.set(Some(now));
        if let Some(spaces) = &ivars.spaces {
            ivars.fullscreen.replace(spaces.fullscreen());
        }
        let playing = games::is_playing();
        let game = playing.then(|| displays::used(self.mtm())).flatten();
        ivars.game.replace(game);
    }

    /// Aplikasi yang sedang dipakai di layar itu.
    pub(super) fn front(&self, display: &str) -> Front {
        let ivars = self.ivars();
        let fullscreen = ivars.fullscreen.borrow();
        Front {
            covers: fullscreen.iter().any(|space| space.is_on(display)),
            game: ivars.game.borrow().as_deref() == Some(display),
        }
    }

    /// Lagu di layar itu disembunyikan, karena layarnya sedang dipenuhi aplikasi.
    pub(super) fn is_hidden(
        &self,
        display: &str,
        state: &sync::State,
        settings: &Settings,
    ) -> bool {
        let fullscreen = self.ivars().fullscreen.borrow();
        let mut on_display = fullscreen.iter().filter(|space| space.is_on(display));
        match settings.fullscreen {
            Fullscreen::Never => false,
            Fullscreen::Always => on_display.next().is_some(),
            Fullscreen::Player => state
                .playback()
                .is_some_and(|song| on_display.any(|space| space.has(&song.app))),
        }
    }
}
