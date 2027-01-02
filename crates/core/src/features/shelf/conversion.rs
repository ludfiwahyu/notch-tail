//! Pilihan saat mengubah format gambar.

use crate::components::painter::Icon;
use crate::components::sheet::Item;
use crate::strings::Strings;

/// Mutu yang terpilih lebih dulu, antara 0 dan 1.
pub const QUALITY: f64 = 0.85;
/// Sisi terpanjang untuk pilihan besar, sedang, dan kecil.
pub const SIZES: [f64; 3] = [1280.0, 640.0, 320.0];
/// Sisi terpanjang yang ditawarkan `Form`, setelah ukuran aslinya.
const STEPS: [f64; 11] = [
    3840.0, 2560.0, 1920.0, 1600.0, 1280.0, 1080.0, 800.0, 640.0, 512.0, 320.0, 256.0,
];
const QUALITY_STEP: f64 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Format {
    Png,
    Jpeg,
    Heic,
    Tiff,
    Bmp,
}

impl Format {
    pub const ALL: [Self; 5] = [Self::Png, Self::Jpeg, Self::Heic, Self::Tiff, Self::Bmp];

    pub fn name(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
            Self::Heic => "HEIC",
            Self::Tiff => "TIFF",
            Self::Bmp => "BMP",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Heic => "heic",
            Self::Tiff => "tiff",
            Self::Bmp => "bmp",
        }
    }

    /// Mutunya bisa dikurangi supaya filenya lebih kecil.
    pub fn is_lossy(self) -> bool {
        matches!(self, Self::Jpeg | Self::Heic)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Conversion {
    pub format: Format,
    /// Antara 0 dan 1. Hanya untuk format yang `is_lossy`.
    pub quality: f64,
    /// Piksel di sisi terpanjang. Gambar yang lebih kecil tidak diperbesar.
    pub max_size: Option<f64>,
    pub keep_metadata: bool,
}

/// Yang diubah pengguna di `Form`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    Format(Format),
    Smaller,
    Larger,
    LowerQuality,
    HigherQuality,
    Metadata,
    /// Mulai mengubah gambarnya.
    Start,
}

/// Pilihan itu sebagai popup.
#[derive(Clone, Debug, PartialEq)]
pub struct Form {
    pub conversion: Conversion,
    /// Format yang bisa dibuat di komputer ini.
    formats: Vec<Format>,
    /// Nama gambarnya.
    name: String,
}

impl Form {
    pub fn new(name: String, formats: Vec<Format>) -> Self {
        let format = formats.first().copied().unwrap_or(Format::Png);
        Self {
            conversion: Conversion {
                format,
                quality: QUALITY,
                max_size: None,
                keep_metadata: true,
            },
            formats,
            name,
        }
    }

    pub fn change(&mut self, change: Change) {
        let conversion = &mut self.conversion;
        let step = |size: f64| STEPS.iter().position(|step| *step == size);
        let index = conversion.max_size.and_then(step);
        match change {
            Change::Format(format) => conversion.format = format,
            Change::Smaller => {
                let next = index.map_or(0, |index| (index + 1).min(STEPS.len() - 1));
                conversion.max_size = Some(STEPS[next]);
            }
            Change::Larger => {
                let next = index.and_then(|index| index.checked_sub(1));
                conversion.max_size = next.map(|next| STEPS[next]);
            }
            Change::LowerQuality => conversion.quality -= QUALITY_STEP,
            Change::HigherQuality => conversion.quality += QUALITY_STEP,
            Change::Metadata => conversion.keep_metadata = !conversion.keep_metadata,
            Change::Start => {}
        }
        conversion.quality = conversion.quality.clamp(QUALITY_STEP, 1.0);
    }

    /// Baris-baris popup-nya. `choice` mengubah setiap pilihan menjadi pilihan popup itu.
    pub fn items<C>(&self, text: &Strings, choice: impl Fn(Change) -> C) -> Vec<Item<C>> {
        let conversion = self.conversion;
        let formats = self.formats.iter();
        let mut items = vec![
            Item::Heading {
                icon: Icon::Image,
                title: text.convert_title.into(),
                details: vec![self.name.clone()],
            },
            Item::Line,
            Item::Options {
                icon: Icon::Image,
                title: text.format,
                options: formats
                    .map(|format| (format.name(), choice(Change::Format(*format))))
                    .collect(),
                selected: self
                    .formats
                    .iter()
                    .position(|format| *format == conversion.format)
                    .unwrap_or(0),
            },
            Item::Stepper {
                icon: Icon::Resize,
                title: text.image_size,
                value: match conversion.max_size {
                    Some(size) => format!("{size} px"),
                    None => text.image_sizes[0].into(),
                },
                choices: [Change::Smaller, Change::Larger].map(&choice),
            },
        ];
        if conversion.format.is_lossy() {
            items.push(Item::Stepper {
                icon: Icon::Quality,
                title: text.quality,
                value: format!("{:.0}%", conversion.quality * 100.0),
                choices: [Change::LowerQuality, Change::HigherQuality].map(&choice),
            });
        }
        items.extend([
            Item::Switch {
                icon: Icon::Info,
                title: text.keep_metadata,
                choice: choice(Change::Metadata),
                on: conversion.keep_metadata,
            },
            Item::Buttons(vec![
                (text.convert, Some(choice(Change::Start))),
                (text.cancel, None),
            ]),
        ]);
        items
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Language;

    fn form() -> Form {
        Form::new("foto.jpg".into(), Format::ALL.into())
    }

    #[test]
    fn sizes_go_from_the_original_to_small_and_back() {
        let mut form = form();
        assert_eq!(form.conversion.max_size, None);
        form.change(Change::Larger);
        assert_eq!(form.conversion.max_size, None);
        form.change(Change::Smaller);
        assert_eq!(form.conversion.max_size, Some(3840.0));
        for _ in 0..20 {
            form.change(Change::Smaller);
        }
        assert_eq!(form.conversion.max_size, Some(256.0));
        for _ in 0..20 {
            form.change(Change::Larger);
        }
        assert_eq!(form.conversion.max_size, None);
        assert!(SIZES.iter().all(|size| STEPS.contains(size)));
    }

    #[test]
    fn quality_stays_between_its_limits() {
        let mut form = form();
        for _ in 0..30 {
            form.change(Change::HigherQuality);
        }
        assert_eq!(form.conversion.quality, 1.0);
        for _ in 0..30 {
            form.change(Change::LowerQuality);
        }
        assert!(form.conversion.quality > 0.0);
    }

    #[test]
    fn quality_is_only_asked_when_it_matters() {
        let text = Language::Indonesian.strings();
        let mut form = form();
        let asks = |form: &Form| {
            let items = form.items(text, |change| change);
            items
                .iter()
                .any(|item| matches!(item, Item::Stepper { title, .. } if *title == text.quality))
        };
        assert!(!asks(&form));
        form.change(Change::Format(Format::Jpeg));
        assert!(asks(&form));
    }
}
