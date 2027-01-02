//! Cermin: gambar kamera di samping pemutar.

use std::cell::{Cell, RefCell};
use std::sync::mpsc;
use std::thread;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::Bool;
use objc2::{MainThreadOnly, sel};
use objc2_app_kit::{NSColor, NSFont, NSFontWeightRegular, NSImage, NSTextAlignment, NSView};
use objc2_av_foundation::{
    AVAuthorizationStatus, AVCaptureDevice, AVCaptureDeviceInput, AVCaptureSession,
    AVCaptureVideoPreviewLayer, AVLayerVideoGravityResizeAspectFill, AVMediaTypeVideo,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_quartz_core::{CALayer, CATransform3D, CATransform3DIdentity};

use crate::components::button::IconButton;
use crate::utils::animation::change;
use crate::utils::drawing::medium;
use crate::utils::drawing::{Paragraph, image, symbol};
use notch_tail_core::features::mirror::{self, Failure};
use notch_tail_core::strings::Strings;

const RADIUS: f64 = 13.0;

/// Kamera yang sudah menyala, dari thread yang menyalakannya.
struct Camera(Retained<AVCaptureSession>);

// SAFETY: AVCaptureSession boleh dinyalakan dan dimatikan dari thread mana pun, dan setelah dikirim
// thread asalnya tidak memakainya lagi.
unsafe impl Send for Camera {}

impl mirror::Camera for Camera {
    fn ask() {
        if authorization() == AVAuthorizationStatus::NotDetermined {
            ask();
        }
    }

    fn open() -> Result<Self, Failure> {
        if authorization() != AVAuthorizationStatus::Authorized {
            return Err(Failure::Denied);
        }
        open_camera().ok_or(Failure::Missing)
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        /// Dimatikan di thread lain, karena bisa makan waktu.
        struct Running(Retained<AVCaptureSession>);
        // SAFETY: sama seperti `Camera`.
        unsafe impl Send for Running {}
        impl Running {
            fn stop(self) {
                // SAFETY: tanpa syarat.
                unsafe { self.0.stopRunning() };
            }
        }
        let running = Running(self.0.clone());
        thread::spawn(move || running.stop());
    }
}

pub struct Mirror {
    /// Berisi latar dan gambar kamera.
    root: Retained<NSView>,
    tile: Retained<CALayer>,
    button: Retained<IconButton>,
    state: RefCell<mirror::Mirror<Camera>>,
    /// Gambar dari kamera yang sedang menyala.
    preview: RefCell<Option<Retained<AVCaptureVideoPreviewLayer>>>,
    /// Ukuran, bentuk, izin, dan bahasa yang sedang digambar.
    drawn: Cell<Option<(NSRect, bool, bool, &'static str)>>,
}

impl Mirror {
    pub fn new(parent: &NSView) -> Self {
        let (root, layer, tile) = (NSView::new(parent.mtm()), CALayer::new(), CALayer::new());
        tile.setMasksToBounds(true);
        tile.setBackgroundColor(Some(&NSColor::colorWithWhite_alpha(0.08, 1.0).CGColor()));
        tile.setBorderColor(Some(&NSColor::colorWithWhite_alpha(1.0, 0.04).CGColor()));
        tile.setBorderWidth(1.0);
        layer.addSublayer(&tile);
        root.setLayer(Some(&layer));
        root.setWantsLayer(true);
        root.setHidden(true);
        parent.addSubview(&root);
        let button = IconButton::new(parent, sel!(tapMirror:));
        button.setHidden(true);
        Self {
            root,
            tile,
            button,
            state: RefCell::default(),
            preview: RefCell::default(),
            drawn: Cell::default(),
        }
    }

    /// Dipanggil tiap tick selama pemutar terbuka. Mengembalikan apakah cerminnya tampil.
    pub fn follow(&self, enabled: bool) -> bool {
        let shown = self.state.borrow_mut().follow(enabled);
        self.follow_camera();
        shown
    }

    /// Tombol di atas notch.
    pub fn toggle(&self) {
        self.state.borrow_mut().toggle();
        self.follow_camera();
    }

    /// Klik di cerminnya. Mengembalikan `true` bila izinnya harus diubah di System Settings.
    pub fn tap(&self) -> bool {
        let denied = self.state.borrow_mut().tap();
        self.follow_camera();
        denied
    }

    /// Kamera tidak pernah menyala selama notch tertutup.
    pub fn stop(&self) {
        self.state.borrow_mut().stop();
        self.follow_camera();
    }

    /// Memasang atau melepas gambar kameranya.
    fn follow_camera(&self) {
        let state = self.state.borrow();
        let mut preview = self.preview.borrow_mut();
        match (state.camera(), &*preview) {
            (Some(camera), None) => {
                let layer = layer(camera);
                self.tile.addSublayer(&layer);
                *preview = Some(layer);
            }
            (None, Some(layer)) => {
                layer.removeFromSuperlayer();
                *preview = None;
            }
            _ => return,
        }
        self.drawn.take();
    }

    pub fn hide(&self) {
        if !self.root.isHidden() {
            self.root.setHidden(true);
            self.button.setHidden(true);
        }
    }

    /// Dipanggil tiap tick selama cerminnya tampil.
    pub fn show(&self, frame: NSRect, round: bool, text: &'static Strings) {
        self.root.setHidden(false);
        self.button.setHidden(false);
        let denied = self.state.borrow().is_denied();
        let drawn = Some((frame, round, denied, text.locale));
        if self.drawn.replace(drawn) == drawn {
            return;
        }
        self.root.setFrame(frame);
        self.button.setFrame(frame);
        self.button.set_label(text.mirror);
        let bounds = NSRect::new(NSPoint::ZERO, frame.size);
        let preview = self.preview.borrow();
        change(None, || {
            self.tile.setFrame(bounds);
            let radius = if round {
                frame.size.width / 2.0
            } else {
                RADIUS
            };
            self.tile.setCornerRadius(radius);
            if let Some(preview) = &*preview {
                preview.setFrame(bounds);
            }
        });
        let picture = preview
            .is_none()
            .then(|| placeholder(frame.size, denied, text));
        self.button.setImage(picture.as_deref());
    }
}

/// Gambar kamera itu, memenuhi kotaknya dan dibalik seperti di cermin.
fn layer(camera: &Camera) -> Retained<AVCaptureVideoPreviewLayer> {
    // SAFETY: sesi ini tetap hidup selama layer-nya, dan konstantanya milik AVFoundation.
    unsafe {
        let layer = AVCaptureVideoPreviewLayer::layerWithSession(&camera.0);
        if let Some(fill) = AVLayerVideoGravityResizeAspectFill {
            layer.setVideoGravity(fill);
        }
        layer.setTransform(CATransform3D {
            m11: -1.0,
            ..CATransform3DIdentity
        });
        layer
    }
}

fn authorization() -> AVAuthorizationStatus {
    // SAFETY: konstanta AVFoundation.
    unsafe {
        AVMediaTypeVideo.map_or(AVAuthorizationStatus::Denied, |video| {
            AVCaptureDevice::authorizationStatusForMediaType(video)
        })
    }
}

/// Menanyakan izinnya, dan menunggu sampai dijawab.
fn ask() {
    let (sender, answer) = mpsc::channel();
    let answered = RcBlock::new(move |_granted: Bool| {
        let _ = sender.send(());
    });
    // SAFETY: bloknya hanya memakai channel, dan disalin oleh AVFoundation.
    unsafe {
        let Some(video) = AVMediaTypeVideo else {
            return;
        };
        AVCaptureDevice::requestAccessForMediaType_completionHandler(video, &answered);
    }
    drop(answered);
    // Gagal bila AVFoundation melepas bloknya tanpa menjawab.
    let _ = answer.recv();
}

/// `None` bila tidak ada kamera, atau kameranya tidak bisa dipakai.
fn open_camera() -> Option<Camera> {
    // SAFETY: sesi ini baru dikirim ke thread lain setelah menyala.
    unsafe {
        let device = AVCaptureDevice::defaultDeviceWithMediaType(AVMediaTypeVideo?)?;
        let input = AVCaptureDeviceInput::deviceInputWithDevice_error(&device)
            .inspect_err(|error| eprintln!("kamera gagal: {}", error.localizedDescription()))
            .ok()?;
        let session = AVCaptureSession::new();
        if !session.canAddInput(&input) {
            return None;
        }
        session.addInput(&input);
        session.startRunning();
        session.isRunning().then_some(Camera(session))
    }
}

fn placeholder(size: NSSize, denied: bool, text: &Strings) -> Retained<NSImage> {
    let gray = NSColor::grayColor();
    let (name, title) = if denied {
        ("exclamationmark.triangle", text.camera_denied)
    } else {
        ("web.camera", text.mirror)
    };
    let font = NSFont::systemFontOfSize_weight(10.0, medium());
    // SAFETY: konstanta AppKit.
    let icon = symbol(
        name,
        size.width / 3.5,
        unsafe { NSFontWeightRegular },
        &gray,
    );
    image(size, || {
        let icon_size = icon.size();
        let label = Paragraph {
            text: title,
            font: &font,
            color: &gray,
            alignment: NSTextAlignment::Center,
            lines: 2,
        };
        let height = label.height(size.width - 16.0);
        let bottom = (size.height - icon_size.height - 8.0 - height) / 2.0;
        icon.drawInRect(NSRect::new(
            NSPoint::new((size.width - icon_size.width) / 2.0, bottom + height + 8.0),
            icon_size,
        ));
        label.draw(NSRect::new(
            NSPoint::new(8.0, bottom),
            NSSize::new(size.width - 16.0, height),
        ));
    })
}
