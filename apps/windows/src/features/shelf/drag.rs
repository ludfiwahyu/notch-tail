//! Membawa isi rak ke aplikasi lain dengan mouse.

use windows::Win32::Foundation::{COLORREF, HWND, POINT, SIZE};
use windows::Win32::Graphics::Gdi::{
    BITMAPINFO, BITMAPINFOHEADER, CreateDIBSection, DIB_RGB_COLORS, DeleteObject, HBITMAP,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IDataObject};
use windows::Win32::System::Ole::{
    DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, DROPEFFECT_NONE,
};
use windows::Win32::UI::Shell::{
    CFSTR_LOGICALPERFORMEDDROPEFFECT, CFSTR_PERFORMEDDROPEFFECT, CLSID_DragDropHelper,
    IDragSourceHelper, SHDRAGIMAGE, SHDoDragDrop,
};
use windows::core::Result;

use super::{Item, data};
use crate::utils::ole;

/// Gambar di bawah kursor selama isinya dibawa.
pub struct Stamp {
    /// Biru, hijau, merah, dan alfa.
    pub pixels: Vec<[u8; 4]>,
    pub width: usize,
}

/// Berjalan sampai tombol mouse dilepas. Mengembalikan `true` bila isinya diterima aplikasi lain.
/// Dengan `copy_only`, aplikasi tujuan tidak boleh memindahkan aslinya.
pub fn carry(window: HWND, items: &[Item], stamp: &Stamp, copy_only: bool) -> Result<bool> {
    let data = data::write(items)?;
    if let Err(error) = attach(&data, stamp) {
        eprintln!("gambar yang dibawa dilewati: {error}");
    }
    let allowed = if copy_only {
        DROPEFFECT_COPY
    } else {
        DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0 | DROPEFFECT_LINK.0)
    };
    // SAFETY: jendelanya milik aplikasi ini.
    let effect = unsafe { SHDoDragDrop(Some(window), &data, None, allowed)? };
    Ok(effect != DROPEFFECT_NONE || was_moved(&data))
}

/// File Explorer yang memindahkan filenya sendiri melaporkannya di sini, bukan di hasil akhirnya.
fn was_moved(data: &IDataObject) -> bool {
    [CFSTR_PERFORMEDDROPEFFECT, CFSTR_LOGICALPERFORMEDDROPEFFECT]
        .into_iter()
        .filter_map(|name| ole::bytes(data, ole::format(name)))
        .any(|effect| effect.iter().take(4).any(|byte| *byte != 0))
}

fn attach(data: &IDataObject, stamp: &Stamp) -> Result<()> {
    let (width, height) = (
        stamp.width as i32,
        (stamp.pixels.len() / stamp.width) as i32,
    );
    let bitmap = bitmap(stamp, width, height)?;
    let look = SHDRAGIMAGE {
        sizeDragImage: SIZE {
            cx: width,
            cy: height,
        },
        ptOffset: POINT {
            x: width / 2,
            y: height / 2,
        },
        hbmpDragImage: bitmap,
        crColorKey: COLORREF(u32::MAX),
    };
    // SAFETY: gambarnya milik Windows sejak fungsinya berhasil, dan dilepas di sini bila gagal.
    unsafe {
        let helper: Result<IDragSourceHelper> =
            CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER);
        helper
            .and_then(|helper| helper.InitializeFromBitmap(&look, data))
            .inspect_err(|_| {
                let _ = DeleteObject(bitmap.into());
            })
    }
}

fn bitmap(stamp: &Stamp, width: i32, height: i32) -> Result<HBITMAP> {
    let mut look = BITMAPINFO::default();
    look.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    look.bmiHeader.biWidth = width;
    // Negatif berarti baris pertama paling atas.
    look.bmiHeader.biHeight = -height;
    look.bmiHeader.biPlanes = 1;
    look.bmiHeader.biBitCount = 32;
    let mut pixels = std::ptr::null_mut();
    // SAFETY: gambarnya sebesar `stamp.pixels`.
    unsafe {
        let bitmap = CreateDIBSection(None, &look, DIB_RGB_COLORS, &mut pixels, None, 0)?;
        let pixels = pixels.cast::<[u8; 4]>();
        pixels.copy_from_nonoverlapping(stamp.pixels.as_ptr(), stamp.pixels.len());
        Ok(bitmap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::{
        DRAGDROP_S_CANCEL, DRAGDROP_S_USEDEFAULTCURSORS, LPARAM, S_OK, WPARAM,
    };
    use windows::Win32::System::Ole::{DoDragDrop, IDropSource, IDropSource_Impl};
    use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::WindowsAndMessaging::{
        GUITHREADINFO, GetGUIThreadInfo, PostMessageW, SetTimer, WM_MOUSEMOVE, WM_TIMER,
    };
    use windows::core::{BOOL, HRESULT, implement, init_sta};

    #[test]
    fn a_picture_follows_the_cursor() {
        let _apartment = init_sta().unwrap();
        let note = Item::Text { text: "isi".into() };
        let data = data::write(&[note]).unwrap();
        let stamp = Stamp {
            pixels: vec![[0, 0, 255, 255]; 20 * 10],
            width: 20,
        };
        attach(&data, &stamp).unwrap();
        assert!(!was_moved(&data));
        let moved = DROPEFFECT_MOVE.0.to_le_bytes();
        ole::set(&data, ole::format(CFSTR_PERFORMEDDROPEFFECT), &moved).unwrap();
        assert!(was_moved(&data));
    }

    #[implement(IDropSource, Agile = false)]
    struct Briefly(Instant);

    impl IDropSource_Impl for Briefly_Impl {
        fn QueryContinueDrag(&self, _escape: BOOL, _keys: MODIFIERKEYS_FLAGS) -> HRESULT {
            if self.0.elapsed() > Duration::from_millis(400) {
                DRAGDROP_S_CANCEL
            } else {
                S_OK
            }
        }

        fn GiveFeedback(&self, _effect: DROPEFFECT) -> HRESULT {
            DRAGDROP_S_USEDEFAULTCURSORS
        }
    }

    /// Seretan hanya ditanya lanjut atau tidak saat ada pesan mouse. Tanpa mouse yang bergerak,
    /// pesannya dikirim dari sini, dan tesnya dihentikan bila seretannya tetap tidak selesai.
    fn end_soon(thread: u32, is_done: Arc<AtomicBool>) {
        let started = Instant::now();
        while !is_done.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(50));
            if started.elapsed() > Duration::from_secs(5) {
                eprintln!("seretannya tidak selesai");
                std::process::abort();
            }
            let mut info = GUITHREADINFO {
                cbSize: size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            // SAFETY: pesannya hanya sampai ke jendela di thread tes ini.
            unsafe {
                if GetGUIThreadInfo(thread, &mut info).is_ok() && !info.hwndCapture.is_invalid() {
                    let _ =
                        PostMessageW(Some(info.hwndCapture), WM_MOUSEMOVE, WPARAM(0), LPARAM(0));
                }
            }
        }
    }

    /// Notch tetap bergerak selama isinya dibawa, karena Windows tetap mengirim pesannya.
    #[test]
    #[ignore = "memulai seretan kosong di layar selama kurang dari satu detik"]
    fn timers_keep_running_while_dragging() {
        use crate::components::panel::Panel;
        use std::rc::Rc;

        let _apartment = init_sta().unwrap();
        let _ole = ole::Ole::start().unwrap();
        let ticks = Rc::new(Cell::new(0));
        let counter = Rc::clone(&ticks);
        let panel = Panel::new(Box::new(move |message, _, _| {
            if message == WM_TIMER {
                counter.set(counter.get() + 1);
            }
            None
        }))
        .unwrap();
        let data = data::write(&[]).unwrap();
        let source: IDropSource = Briefly(Instant::now()).into();
        let mut effect = DROPEFFECT_NONE;
        let is_done = Arc::new(AtomicBool::new(false));
        // SAFETY: hanya membaca nomor thread ini.
        let thread = unsafe { GetCurrentThreadId() };
        let guard = std::thread::spawn({
            let is_done = Arc::clone(&is_done);
            move || end_soon(thread, is_done)
        });
        // SAFETY: semua objeknya hidup selama fungsinya berjalan.
        let result = unsafe {
            SetTimer(Some(panel.window), 1, 15, None);
            DoDragDrop(&data, &source, DROPEFFECT_COPY, &mut effect)
        };
        is_done.store(true, Ordering::Relaxed);
        guard.join().unwrap();
        println!("{result:?}, {} tick", ticks.get());
        assert!(ticks.get() > 5);
    }
}
