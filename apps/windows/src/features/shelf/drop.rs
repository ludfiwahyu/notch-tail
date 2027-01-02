//! Menerima isi yang dibawa ke notch dengan mouse.

use std::cell::Cell;
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, POINT, POINTL, RECT};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IDataObject};
use windows::Win32::System::Ole::{
    DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl,
    RegisterDragDrop, RevokeDragDrop,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::{CLSID_DragDropHelper, IDropTargetHelper};
use windows::core::{Ref, Result, implement};

use super::strip::Target;
use super::{Item, Shelf, data};
use crate::utils::local::Local;

/// Yang sedang dibawa di atas satu notch. Diperiksa notch tiap tick.
#[derive(Default)]
pub struct Landing {
    /// Raknya dipakai.
    pub enabled: Cell<bool>,
    /// Kotak berbagi, dalam piksel layar.
    pub share: Cell<RECT>,
    over: Cell<bool>,
    target: Cell<Option<Target>>,
    dropped: Cell<Option<(Target, Vec<Item>)>>,
}

impl Landing {
    /// Ada isi yang bisa dititipkan di atas notch.
    pub fn is_over(&self) -> bool {
        self.over.get()
    }

    /// Kotak yang akan menerimanya.
    pub fn target(&self) -> Option<Target> {
        self.target.get()
    }

    pub fn leave(&self) {
        self.over.set(false);
        self.target.set(None);
    }

    /// Yang baru saja dilepas.
    pub fn take(&self) -> Option<(Target, Vec<Item>)> {
        self.dropped.take()
    }

    /// `own` berarti isinya berasal dari rak sendiri. Mengembalikan akibat yang boleh dipilih.
    fn follow(&self, (x, y): (i32, i32), own: bool, allowed: DROPEFFECT) -> DROPEFFECT {
        let share = self.share.get();
        let over_share =
            (share.left..share.right).contains(&x) && (share.top..share.bottom).contains(&y);
        // Aslinya tidak pernah diambil dari aplikasi asalnya.
        let effect = [DROPEFFECT_COPY, DROPEFFECT_LINK]
            .into_iter()
            .find(|effect| allowed.0 & effect.0 != 0);
        let target = Target::of(over_share, own).filter(|_| self.over.get() && effect.is_some());
        self.target.set(target);
        effect
            .filter(|_| target.is_some())
            .unwrap_or(DROPEFFECT_NONE)
    }
}

/// Jendela itu menerima isi yang dibawa selama nilainya ada.
pub struct Registration(HWND);

impl Registration {
    pub fn new(window: HWND, landing: &Rc<Landing>, shelf: &Rc<Shelf>) -> Result<Self> {
        let receiver = Receiver {
            window,
            landing: Rc::clone(landing),
            shelf: Rc::clone(shelf),
            // SAFETY: tanpa syarat selain COM sudah dimulai di thread ini.
            picture: unsafe {
                CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER).ok()
            },
        };
        let receiver: IDropTarget = Object(Local::new(receiver)).into();
        // SAFETY: dicabut lagi oleh Drop, sebelum jendelanya dihancurkan.
        unsafe { RegisterDragDrop(window, &receiver)? };
        Ok(Self(window))
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        // SAFETY: gagal hanya bila jendelanya sudah tidak ada.
        let _ = unsafe { RevokeDragDrop(self.0) };
    }
}

struct Receiver {
    window: HWND,
    landing: Rc<Landing>,
    shelf: Rc<Shelf>,
    /// Menggambar yang sedang dibawa di bawah kursor.
    picture: Option<IDropTargetHelper>,
}

impl Receiver {
    fn is_own(&self) -> bool {
        !self.shelf.carried.borrow().is_empty()
    }

    /// # Safety
    /// `effect` adalah alamat dari OLE, yang berisi akibat yang diizinkan asalnya.
    unsafe fn follow(&self, point: &POINTL, effect: *mut DROPEFFECT) -> (POINT, DROPEFFECT) {
        let place = (point.x, point.y);
        // SAFETY: dijamin pemanggilnya.
        let chosen = unsafe {
            let chosen = self.landing.follow(place, self.is_own(), *effect);
            *effect = chosen;
            chosen
        };
        let point = POINT {
            x: point.x,
            y: point.y,
        };
        (point, chosen)
    }
}

#[implement(IDropTarget, Agile = false)]
struct Object(Local<Receiver>);

impl IDropTarget_Impl for Object_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let (this, data) = (self.0.get()?, data.ok()?);
        let accepted = this.landing.enabled.get() && data::is_accepted(data);
        this.landing.over.set(accepted);
        // SAFETY: alamatnya dari OLE.
        let (point, effect) = unsafe { this.follow(point, effect) };
        if let Some(picture) = &this.picture {
            // SAFETY: semua alamatnya hidup selama fungsinya berjalan.
            let _ = unsafe { picture.DragEnter(this.window, data, &point, effect) };
        }
        Ok(())
    }

    fn DragOver(
        &self,
        _keys: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let this = self.0.get()?;
        // SAFETY: alamatnya dari OLE.
        let (point, effect) = unsafe { this.follow(point, effect) };
        if let Some(picture) = &this.picture {
            // SAFETY: `point` hidup selama fungsinya berjalan.
            let _ = unsafe { picture.DragOver(&point, effect) };
        }
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        let this = self.0.get()?;
        this.landing.leave();
        if let Some(picture) = &this.picture {
            // SAFETY: tanpa syarat.
            let _ = unsafe { picture.DragLeave() };
        }
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let (this, data) = (self.0.get()?, data.ok()?);
        // SAFETY: alamatnya dari OLE.
        let (point, effect) = unsafe { this.follow(point, effect) };
        if let Some(picture) = &this.picture {
            // SAFETY: semua alamatnya hidup selama fungsinya berjalan.
            let _ = unsafe { picture.Drop(data, &point, effect) };
        }
        if let Some(target) = this.landing.target() {
            let own = this.shelf.carried.borrow().clone();
            let items = if own.is_empty() {
                data::read(data)
            } else {
                own
            };
            this.landing.dropped.set(Some((target, items)));
        }
        this.landing.leave();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Ole::DROPEFFECT_MOVE;

    #[test]
    fn content_is_copied_into_the_box_below_the_cursor() {
        let landing = Landing::default();
        landing.share.set(RECT {
            left: 10,
            top: 10,
            right: 20,
            bottom: 20,
        });
        let (share, shelf) = ((15, 15), (40, 15));
        let all = DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0 | DROPEFFECT_LINK.0);
        assert_eq!(landing.follow(shelf, false, all), DROPEFFECT_NONE);
        assert_eq!(landing.target(), None, "tidak ada yang dibawa");

        landing.over.set(true);
        assert_eq!(landing.follow(shelf, false, all), DROPEFFECT_COPY);
        assert_eq!(landing.target(), Some(Target::Shelf));
        assert_eq!(
            landing.follow(share, false, DROPEFFECT_LINK),
            DROPEFFECT_LINK
        );
        assert_eq!(landing.target(), Some(Target::Share));
        assert_eq!(landing.follow(share, true, all), DROPEFFECT_COPY);
        assert_eq!(landing.follow(shelf, true, all), DROPEFFECT_NONE);
        assert_eq!(
            landing.follow(shelf, false, DROPEFFECT_MOVE),
            DROPEFFECT_NONE
        );
        assert_eq!(landing.target(), None, "aslinya tidak boleh hilang");
        landing.leave();
        assert!(!landing.is_over());
    }
}
