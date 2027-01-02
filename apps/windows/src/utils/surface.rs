//! Permukaan gambar sebuah jendela di kartu grafis.

use std::ffi::c_void;

use windows::Win32::Foundation::{HMODULE, HWND};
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
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_UNKNOWN,
    DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{Error, Interface, Result};

use crate::utils::drawing::Canvas;

/// Ukuran permukaan dalam piksel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extent {
    pub width: u32,
    pub height: u32,
    /// Letak titik asal gambarnya dari sudut kiri atas.
    pub origin: (i32, i32),
    /// Piksel per poin.
    pub pixels: f64,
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
    pub fn new(window: HWND, size: &Extent) -> Result<Self> {
        Self::at(window, size, true)
    }

    /// Gambarnya ada di belakang jendela-jendela di dalam `window`, misalnya kotak teks.
    pub fn behind_children(window: HWND, size: &Extent) -> Result<Self> {
        Self::at(window, size, false)
    }

    fn at(window: HWND, size: &Extent, topmost: bool) -> Result<Self> {
        let look = DXGI_SWAP_CHAIN_DESC1 {
            Width: size.width,
            Height: size.height,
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
            let canvas = Canvas::new(&device.cast()?, size.origin, size.pixels)?;
            let composition: IDCompositionDevice =
                DCompositionCreateDevice(&device.cast::<IDXGIDevice>()?)?;
            let target = composition.CreateTargetForHwnd(window, topmost)?;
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

    /// Ukuran jendelanya berubah. Isinya harus digambar lagi.
    pub fn resize(&mut self, size: &Extent) -> Result<()> {
        // SAFETY: buffer lama sudah dilepas di akhir `draw`.
        unsafe {
            self.chain.ResizeBuffers(
                0,
                size.width,
                size.height,
                DXGI_FORMAT_UNKNOWN,
                DXGI_SWAP_CHAIN_FLAG(0),
            )?;
        }
        self.canvas.rescale(size.origin, size.pixels);
        Ok(())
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

    /// Satu frame sebagai piksel biru, hijau, merah, dan alfa, beserta lebarnya. Tidak tampil di layar.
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
