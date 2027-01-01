//! Cermin: gambar kamera di samping pemutar.

use std::cell::{Cell, RefCell};
use std::sync::mpsc::{self, Receiver};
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
use notch_tail_core::strings::Strings;

const RADIUS: f64 = 13.0;

/// Kamera yang sudah menyala, dari thread yang menyalakannya.
struct Camera(Retained<AVCaptureSession>);

// SAFETY: AVCaptureSession boleh dinyalakan dan dimatikan dari thread mana pun, dan setelah dikirim
// thread asalnya tidak memakainya lagi.
unsafe impl Send for Camera {}

pub struct Mirror {
    /// Berisi latar dan gambar kamera.
    root: Retained<NSView>,
    tile: Retained<CALayer>,
    button: Retained<IconButton>,
    expanded: Cell<bool>,
    /// Jawaban atas permintaan izin kamera.
    answer: RefCell<Option<Receiver<bool>>>,
    starting: RefCell<Option<Receiver<Camera>>>,
    running: RefCell<Option<(Camera, Retained<AVCaptureVideoPreviewLayer>)>>,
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
            expanded: Cell::default(),
            answer: RefCell::default(),
            starting: RefCell::default(),
            running: RefCell::default(),
            drawn: Cell::default(),
        }
    }

    pub fn is_expanded(&self) -> bool {
        self.expanded.get()
    }

    /// Tombol di atas notch.
    pub fn toggle(&self) {
        let expanded = !self.expanded.get();
        self.expanded.set(expanded);
        if expanded {
            self.start();
        } else {
            self.stop();
        }
    }

    /// Klik di cerminnya. Mengembalikan `true` bila izinnya harus diubah di System Settings.
    pub fn tap(&self) -> bool {
        if self.running.borrow().is_some() {
            self.stop();
        } else if is_denied() {
            return true;
        } else {
            self.start();
        }
        false
    }

    fn start(&self) {
        match authorization() {
            AVAuthorizationStatus::Authorized => {}
            AVAuthorizationStatus::NotDetermined => {
                self.answer.replace(Some(ask()));
                return;
            }
            _ => return,
        }
        if self.starting.borrow().is_some() || self.running.borrow().is_some() {
            return;
        }
        let (sender, started) = mpsc::channel();
        self.starting.replace(Some(started));
        // Menyalakan kamera bisa makan waktu sedetik.
        thread::spawn(move || {
            if let Some(camera) = open_camera()
                && let Err(unwanted) = sender.send(camera)
            {
                // Cerminnya sudah ditutup lagi.
                // SAFETY: tanpa syarat.
                unsafe { unwanted.0.0.stopRunning() };
            }
        });
    }

    /// Kamera tidak pernah menyala selama notch tertutup.
    pub fn stop(&self) {
        self.starting.take();
        self.answer.take();
        if let Some((camera, preview)) = self.running.take() {
            preview.removeFromSuperlayer();
            thread::spawn(move || {
                let camera = camera;
                // SAFETY: tanpa syarat.
                unsafe { camera.0.stopRunning() };
            });
            self.drawn.take();
        }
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
        let answer = self.answer.borrow().as_ref().map(Receiver::try_recv);
        if let Some(Ok(granted)) = answer {
            self.answer.take();
            if granted {
                self.start();
            }
        }
        let started = self.starting.borrow().as_ref().map(Receiver::try_recv);
        match started {
            Some(Ok(camera)) => {
                self.starting.take();
                self.attach(camera);
            }
            Some(Err(mpsc::TryRecvError::Disconnected)) => {
                self.starting.take();
            }
            _ => {}
        }

        let drawn = Some((frame, round, is_denied(), text.locale));
        if self.drawn.replace(drawn) == drawn {
            return;
        }
        self.root.setFrame(frame);
        self.button.setFrame(frame);
        self.button.set_label(text.mirror);
        let bounds = NSRect::new(NSPoint::ZERO, frame.size);
        let running = self.running.borrow();
        change(None, || {
            self.tile.setFrame(bounds);
            let radius = if round {
                frame.size.width / 2.0
            } else {
                RADIUS
            };
            self.tile.setCornerRadius(radius);
            if let Some((_, preview)) = &*running {
                preview.setFrame(bounds);
            }
        });
        let picture = running
            .is_none()
            .then(|| placeholder(frame.size, is_denied(), text));
        self.button.setImage(picture.as_deref());
    }

    fn attach(&self, camera: Camera) {
        // SAFETY: sesi ini tetap hidup selama layer-nya, dan konstantanya milik AVFoundation.
        let preview = unsafe {
            let preview = AVCaptureVideoPreviewLayer::layerWithSession(&camera.0);
            if let Some(fill) = AVLayerVideoGravityResizeAspectFill {
                preview.setVideoGravity(fill);
            }
            preview.setTransform(CATransform3D {
                m11: -1.0,
                ..CATransform3DIdentity
            });
            preview
        };
        self.tile.addSublayer(&preview);
        self.running.replace(Some((camera, preview)));
        self.drawn.take();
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

fn is_denied() -> bool {
    let status = authorization();
    status == AVAuthorizationStatus::Denied || status == AVAuthorizationStatus::Restricted
}

fn ask() -> Receiver<bool> {
    let (sender, answer) = mpsc::channel();
    let answered = RcBlock::new(move |granted: Bool| {
        let _ = sender.send(granted.as_bool());
    });
    // SAFETY: bloknya hanya memakai channel, dan disalin oleh AVFoundation.
    unsafe {
        if let Some(video) = AVMediaTypeVideo {
            AVCaptureDevice::requestAccessForMediaType_completionHandler(video, &answered);
        }
    }
    answer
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
