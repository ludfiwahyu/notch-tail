//! Jendela transparan di atas semua jendela lain, dan permukaan gambarnya.

use std::cell::Cell;
use std::ffi::c_void;

use windows::Win32::Foundation::{
    COLORREF, ERROR_CLASS_ALREADY_EXISTS, GetLastError, HMODULE, HWND, LPARAM, LRESULT, RECT,
    WPARAM,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Error, Interface, PCWSTR, Result, w};

use crate::notch::displays::Place;
use crate::utils::drawing::Canvas;

const CLASS: PCWSTR = w!("NotchTail");

/// Menangani pesan jendela. `None` berarti pesannya diteruskan ke Windows.
pub type Handler = Box<dyn Fn(u32, WPARAM, LPARAM) -> Option<LRESULT>>;

pub struct Panel {
    pub window: HWND,
    handler: *mut Handler,
    clickable: Cell<bool>,
    visible: Cell<bool>,
}

impl Panel {
    /// Jendelanya belum tampil.
    pub fn new(handler: Handler) -> Result<Self> {
        // SAFETY: kelasnya didaftarkan sekali, dan `handler` dilepas setelah jendelanya dihancurkan.
        unsafe {
            let instance = GetModuleHandleW(None)?.into();
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(receive),
                hInstance: instance,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: CLASS,
                ..Default::default()
            };
            // Kelasnya tetap terdaftar setelah jendela sebelumnya ditutup.
            if RegisterClassExW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return Err(Error::from_thread());
            }
            // Tidak mengambil fokus, tidak ada di taskbar, dan klik tembus sampai diminta.
            let style = WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE
                | WS_EX_NOREDIRECTIONBITMAP
                | WS_EX_LAYERED
                | WS_EX_TRANSPARENT;
            let window = CreateWindowExW(
                style,
                CLASS,
                w!("Notch Tail"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance),
                None,
            )?;
            SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA)?;
            let handler = Box::into_raw(Box::new(handler));
            SetWindowLongPtrW(window, GWLP_USERDATA, handler as isize);
            Ok(Self {
                window,
                handler,
                clickable: Cell::new(false),
                visible: Cell::new(false),
            })
        }
    }

    pub fn place(
        &self,
        RECT {
            left,
            top,
            right,
            bottom,
        }: RECT,
    ) -> Result<()> {
        // SAFETY: jendelanya milik Panel ini.
        unsafe {
            SetWindowPos(
                self.window,
                Some(HWND_TOPMOST),
                left,
                top,
                right - left,
                bottom - top,
                SWP_NOACTIVATE,
            )
        }
    }

    /// Kembali ke atas jendela lain yang juga selalu di atas.
    pub fn raise(&self) {
        // SAFETY: jendelanya milik Panel ini. Gagal berarti urutannya tidak berubah.
        unsafe {
            let _ = SetWindowPos(
                self.window,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    pub fn show(&self, visible: bool) {
        if self.visible.replace(visible) != visible {
            let command = if visible { SW_SHOWNOACTIVATE } else { SW_HIDE };
            // SAFETY: jendelanya milik Panel ini.
            let _ = unsafe { ShowWindow(self.window, command) };
        }
    }

    /// Selama `false`, klik sampai ke jendela di belakangnya.
    pub fn set_clickable(&self, clickable: bool) {
        if self.clickable.replace(clickable) == clickable {
            return;
        }
        // SAFETY: jendelanya milik Panel ini.
        unsafe {
            let style = GetWindowLongPtrW(self.window, GWL_EXSTYLE);
            let transparent = WS_EX_TRANSPARENT.0 as isize;
            let style = if clickable {
                style & !transparent
            } else {
                style | transparent
            };
            SetWindowLongPtrW(self.window, GWL_EXSTYLE, style);
        }
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        // SAFETY: setelah jendelanya dihancurkan, tidak ada lagi yang memakai `handler`.
        unsafe {
            SetWindowLongPtrW(self.window, GWLP_USERDATA, 0);
            let _ = DestroyWindow(self.window);
            drop(Box::from_raw(self.handler));
        }
    }
}

unsafe extern "system" fn receive(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: isinya null, atau alamat Handler yang hidup selama jendelanya ada.
    unsafe {
        let handler = GetWindowLongPtrW(window, GWLP_USERDATA) as *const Handler;
        let handled = handler
            .as_ref()
            .and_then(|handler| handler(message, wparam, lparam));
        handled.unwrap_or_else(|| DefWindowProcW(window, message, wparam, lparam))
    }
}

/// Permukaan gambar jendela di satu kartu grafis. Dibuat ulang bila kartu grafisnya berganti.
pub struct Surface {
    pub canvas: Canvas,
    chain: IDXGISwapChain1,
    // Gambarnya hilang dari layar bila salah satunya dilepas.
    _composition: (
        IDCompositionDevice,
        IDCompositionTarget,
        IDCompositionVisual,
    ),
}

impl Surface {
    pub fn new(window: HWND, place: &Place) -> Result<Self> {
        let size = place.window;
        let (width, height) = (size.right - size.left, size.bottom - size.top);
        let look = DXGI_SWAP_CHAIN_DESC1 {
            Width: width as u32,
            Height: height as u32,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            ..Default::default()
        };
        // SAFETY: semua objeknya dipakai di thread yang membuatnya, dan `window` masih ada.
        unsafe {
            let device: IDXGIDevice1 = device()?.cast()?;
            // Frame tidak menumpuk, supaya gerakannya langsung mengikuti kursor.
            device.SetMaximumFrameLatency(1)?;
            let factory: IDXGIFactory2 = device.GetAdapter()?.GetParent()?;
            let chain = factory.CreateSwapChainForComposition(&device, &look, None)?;
            let canvas = Canvas::new(&device.cast()?, width, place.pixels)?;
            let composition: IDCompositionDevice =
                DCompositionCreateDevice(&device.cast::<IDXGIDevice>()?)?;
            let target = composition.CreateTargetForHwnd(window, true)?;
            let visual = composition.CreateVisual()?;
            visual.SetContent(&chain)?;
            target.SetRoot(&visual)?;
            composition.Commit()?;
            Ok(Self {
                canvas,
                chain,
                _composition: (composition, target, visual),
            })
        }
    }

    /// Menggambar satu frame, lalu menunggu giliran layarnya.
    pub fn draw(&self, draw: impl FnOnce(&Canvas) -> Result<()>) -> Result<()> {
        // SAFETY: buffer-nya dilepas sebelum ditampilkan.
        unsafe {
            let buffer: IDXGISurface = self.chain.GetBuffer(0)?;
            self.canvas.frame(&buffer, draw)?;
            drop(buffer);
            self.chain.Present(1, DXGI_PRESENT(0)).ok()
        }
    }

    /// Satu frame sebagai piksel biru, hijau, merah, dan alfa, beserta lebarnya.
    #[cfg(test)]
    pub fn picture(
        &self,
        draw: impl FnOnce(&Canvas) -> Result<()>,
    ) -> Result<(Vec<[u8; 4]>, usize)> {
        use windows::Win32::Graphics::Direct3D11::*;

        // SAFETY: `mapped` hanya dibaca sebelum `Unmap`, sebanyak ukuran teksturnya.
        unsafe {
            let screen: ID3D11Texture2D = self.chain.GetBuffer(0)?;
            let device = screen.GetDevice()?;
            let context = device.GetImmediateContext()?;
            let mut look = D3D11_TEXTURE2D_DESC::default();
            screen.GetDesc(&mut look);
            look.BindFlags = D3D11_BIND_RENDER_TARGET.0 as u32;
            look.MiscFlags = 0;
            let create = |look: &D3D11_TEXTURE2D_DESC| {
                let mut texture = None;
                device.CreateTexture2D(look, None, Some(&mut texture))?;
                texture.ok_or_else(Error::empty)
            };
            let target = create(&look)?;
            self.canvas.frame(&target.cast()?, draw)?;
            look.BindFlags = 0;
            look.Usage = D3D11_USAGE_STAGING;
            look.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            let copy = create(&look)?;
            context.CopyResource(&copy, &target);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            context.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            let width = look.Width as usize;
            let mut pixels = Vec::with_capacity(width * look.Height as usize);
            for row in 0..look.Height as usize {
                let start = mapped
                    .pData
                    .cast::<u8>()
                    .add(row * mapped.RowPitch as usize);
                pixels.extend_from_slice(std::slice::from_raw_parts(start.cast(), width));
            }
            context.Unmap(&copy, 0);
            Ok((pixels, width))
        }
    }
}

/// Kartu grafis, atau penggambar lewat prosesor bila tidak ada.
fn device() -> Result<ID3D11Device> {
    let create = |kind: D3D_DRIVER_TYPE| {
        let mut device = None;
        // SAFETY: `device` hidup selama ditulis.
        unsafe {
            D3D11CreateDevice(
                None,
                kind,
                HMODULE(std::ptr::null_mut::<c_void>()),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )?;
        }
        device.ok_or_else(Error::empty)
    };
    create(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| create(D3D_DRIVER_TYPE_WARP))
}
