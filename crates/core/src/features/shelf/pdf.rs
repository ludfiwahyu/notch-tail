//! Menulis PDF dengan satu gambar di setiap halamannya.

use std::io::{self, Write};

use flate2::Compression;
use flate2::write::ZlibEncoder;

/// Poin per inci, satuan ukuran halaman PDF.
const POINTS: f64 = 72.0;
/// Sisi halaman paling panjang yang dibuka semua pembaca PDF, dalam poin.
const LONGEST_SIDE: f64 = 14_400.0;
/// Nomor objek daftar isi dan daftar halaman. Objek setiap halaman menyusul setelahnya.
const CATALOG: usize = 1;
const PAGES: usize = 2;

pub enum Pixels {
    /// Isi file JPEG berwarna RGB. Cocok untuk foto.
    Jpeg(Vec<u8>),
    /// Merah, hijau, dan biru. Tidak kehilangan mutu, jadi cocok untuk tangkapan layar.
    Rgb(Vec<u8>),
}

/// Gambar yang mengisi satu halaman.
pub struct Image {
    pub pixels: Pixels,
    pub width: u32,
    pub height: u32,
    /// Piksel per inci, yang menentukan ukuran halamannya.
    pub dpi: f64,
}

/// PDF yang ditulis satu per satu halamannya, supaya semua gambarnya tidak ada di memori sekaligus.
pub struct Document<W> {
    output: W,
    written: u64,
    /// Letak setiap objek di filenya, mulai dari objek nomor 1.
    objects: Vec<u64>,
    /// Nomor objek setiap halaman.
    pages: Vec<usize>,
}

impl<W: Write> Document<W> {
    pub fn new(output: W) -> io::Result<Self> {
        let mut document = Self {
            output,
            written: 0,
            objects: vec![0; PAGES],
            pages: Vec::new(),
        };
        // Huruf di luar ASCII menandakan isinya bukan teks.
        document.write(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n")?;
        Ok(document)
    }

    pub fn add(&mut self, image: &Image) -> io::Result<()> {
        let &Image { width, height, .. } = image;
        let about = format!(
            "/Type /XObject /Subtype /Image /Width {width} /Height {height} \
             /ColorSpace /DeviceRGB /BitsPerComponent 8"
        );
        let picture = match &image.pixels {
            Pixels::Jpeg(data) => self.stream(&format!("{about} /Filter /DCTDecode"), data)?,
            Pixels::Rgb(pixels) => {
                let about = format!(
                    "{about} /Filter /FlateDecode /DecodeParms \
                     << /Predictor 15 /Colors 3 /BitsPerComponent 8 /Columns {width} >>"
                );
                self.stream(&about, &deflate(pixels, width as usize * 3)?)?
            }
        };
        let [width, height] = page_size(image);
        let drawing = format!("q {width:.2} 0 0 {height:.2} 0 0 cm /I Do Q");
        let content = self.stream("", drawing.as_bytes())?;
        let page = self.start_object()?;
        self.write(
            format!(
                "<< /Type /Page /Parent {PAGES} 0 R /MediaBox [0 0 {width:.2} {height:.2}] \
                 /Contents {content} 0 R /Resources << /XObject << /I {picture} 0 R >> >> >>\n\
                 endobj\n"
            )
            .as_bytes(),
        )?;
        self.pages.push(page);
        Ok(())
    }

    pub fn finish(mut self) -> io::Result<W> {
        let pages: Vec<_> = self
            .pages
            .iter()
            .map(|page| format!("{page} 0 R"))
            .collect();
        let (count, pages) = (pages.len(), pages.join(" "));
        for (object, content) in [
            (CATALOG, format!("/Type /Catalog /Pages {PAGES} 0 R")),
            (
                PAGES,
                format!("/Type /Pages /Count {count} /Kids [{pages}]"),
            ),
        ] {
            self.objects[object - 1] = self.written;
            self.write(format!("{object} 0 obj\n<< {content} >>\nendobj\n").as_bytes())?;
        }
        let (start, size) = (self.written, self.objects.len() + 1);
        let mut table = format!("xref\n0 {size}\n0000000000 65535 f \n");
        for place in &self.objects {
            table += &format!("{place:010} 00000 n \n");
        }
        self.write(
            format!(
                "{table}trailer\n<< /Size {size} /Root {CATALOG} 0 R >>\n\
                 startxref\n{start}\n%%EOF\n"
            )
            .as_bytes(),
        )?;
        self.output.flush()?;
        Ok(self.output)
    }

    /// Objek berisi `data`. Mengembalikan nomornya.
    fn stream(&mut self, about: &str, data: &[u8]) -> io::Result<usize> {
        let object = self.start_object()?;
        let length = data.len();
        self.write(format!("<< {about} /Length {length} >>\nstream\n").as_bytes())?;
        self.write(data)?;
        self.write(b"\nendstream\nendobj\n")?;
        Ok(object)
    }

    fn start_object(&mut self) -> io::Result<usize> {
        self.objects.push(self.written);
        let object = self.objects.len();
        self.write(format!("{object} 0 obj\n").as_bytes())?;
        Ok(object)
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.written += bytes.len() as u64;
        self.output.write_all(bytes)
    }
}

/// Lebar dan tinggi halaman dalam poin.
fn page_size(image: &Image) -> [f64; 2] {
    let dpi = if image.dpi > 0.0 { image.dpi } else { POINTS };
    let size = [image.width, image.height].map(|side| f64::from(side) * POINTS / dpi);
    let scale = (LONGEST_SIDE / size[0].max(size[1])).min(1.0);
    size.map(|side| side * scale)
}

/// Setiap baris ditulis sebagai selisih dari baris di atasnya, yang jauh lebih kecil setelah
/// dikompres.
fn deflate(pixels: &[u8], row: usize) -> io::Result<Vec<u8>> {
    /// Nomor cara itu di PNG, yang juga dipakai PDF.
    const UP: u8 = 2;
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    let mut above = vec![0; row];
    let mut line = vec![UP; row + 1];
    for pixels in pixels.chunks_exact(row) {
        for ((change, pixel), above) in line[1..].iter_mut().zip(pixels).zip(&above) {
            *change = pixel.wrapping_sub(*above);
        }
        encoder.write_all(&line)?;
        above.copy_from_slice(pixels);
    }
    encoder.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::read::ZlibDecoder;
    use std::io::Read;

    fn image(pixels: Pixels, width: u32, height: u32, dpi: f64) -> Image {
        Image {
            pixels,
            width,
            height,
            dpi,
        }
    }

    fn find(data: &[u8], wanted: &str) -> Option<usize> {
        let mut windows = data.windows(wanted.len());
        windows.position(|window| window == wanted.as_bytes())
    }

    #[test]
    fn every_object_is_where_the_table_says() {
        let mut document = Document::new(Vec::new()).unwrap();
        let screenshot = Pixels::Rgb(vec![200; 30 * 20 * 3]);
        document.add(&image(screenshot, 30, 20, 96.0)).unwrap();
        let photo = Pixels::Jpeg(b"\xFF\xD8 isi \xFF\xD9".into());
        document.add(&image(photo, 400, 300, 300.0)).unwrap();
        let pdf = document.finish().unwrap();
        assert!(find(&pdf, "/Count 2").is_some());
        assert!(find(&pdf, "/MediaBox [0 0 22.50 15.00]").is_some());
        assert!(find(&pdf, "/MediaBox [0 0 96.00 72.00]").is_some());

        let text = String::from_utf8_lossy(&pdf[pdf.len() - 40..]).into_owned();
        let start = text.lines().rev().nth(1).unwrap().parse::<usize>().unwrap();
        let table = std::str::from_utf8(&pdf[start..]).unwrap();
        assert!(table.starts_with("xref\n0 9\n"));
        for (object, line) in table.lines().skip(3).take(8).enumerate() {
            // Setiap baris tepat 20 byte, termasuk pergantian barisnya.
            assert_eq!(line.len(), 19);
            let place: usize = line[..10].parse().unwrap();
            let expected = format!("{} 0 obj\n", object + 1);
            assert!(pdf[place..].starts_with(expected.as_bytes()), "{line}");
        }
    }

    #[test]
    fn pixels_survive_a_round_trip() {
        let pixels: Vec<u8> = (0..5 * 4 * 3).map(|index| (index * 37) as u8).collect();
        let packed = deflate(&pixels, 15).unwrap();
        let mut lines = Vec::new();
        ZlibDecoder::new(&*packed).read_to_end(&mut lines).unwrap();
        let mut above = vec![0u8; 15];
        let mut result: Vec<u8> = Vec::new();
        for line in lines.as_chunks::<16>().0 {
            assert_eq!(line[0], 2);
            for (above, change) in above.iter_mut().zip(&line[1..]) {
                *above = above.wrapping_add(*change);
            }
            result.extend(&above);
        }
        assert_eq!(result, pixels);
    }

    #[test]
    fn pages_are_never_too_large() {
        let size = |width, height, dpi| page_size(&image(Pixels::Rgb(vec![]), width, height, dpi));
        assert_eq!(size(2000, 1000, 0.0), [2000.0, 1000.0]);
        assert_eq!(size(28_800, 100, 72.0), [14_400.0, 50.0]);
    }
}
