//! Isi editor lirik: baris-barisnya, yang sedang dipilih, dan riwayat perubahannya.
//!
//! Letak di dalam teks sebuah baris memakai satuan UTF-16, seperti di kotak teks semua platform.

use std::mem;
use std::rc::Rc;

use crate::features::lyrics::lrc;
use crate::features::lyrics::search::Candidate;

/// Banyaknya perubahan yang bisa diurungkan.
const MOST_UNDO: usize = 500;

/// Asal lirik yang sedang dibuka.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Origin {
    /// Yang tersimpan untuk lagunya.
    #[default]
    Saved,
    /// Hasil pencarian yang dipilih.
    Found(Rc<Candidate>),
    /// Ditempel dari papan klip.
    Pasted,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    /// Waktunya sebelum semua baris digeser bersama.
    base: Option<i64>,
    pub text: String,
}

/// Yang kembali saat sebuah perubahan diurungkan.
#[derive(Clone, Default)]
struct Content {
    lines: Vec<Line>,
    /// Geseran semua baris sejak liriknya dibuka. Waktu aslinya disimpan, jadi baris yang mentok di
    /// awal lagu kembali ke tempatnya bila digeser balik.
    shifted: i64,
    selected: Option<usize>,
    origin: Origin,
    /// Isinya saat dibuka.
    original: Rc<str>,
}

#[derive(Default)]
pub struct Sheet {
    now: Content,
    before: Vec<Content>,
    after: Vec<Content>,
    /// Perubahan terakhir adalah ketikan di baris yang dipilih. Ketikan berikutnya diurungkan
    /// bersamanya.
    typing: bool,
    /// Tempat kursor teks di baris yang baru dipilih.
    cursor: Option<usize>,
    version: u64,
}

impl Content {
    fn new(lrc: &str, origin: Origin) -> Self {
        let lines = lrc::rows(lrc).into_iter().map(|(time, text)| Line {
            base: time.map(rounded),
            text,
        });
        let mut content = Self {
            lines: lines.collect(),
            origin,
            ..Self::default()
        };
        content.original = content.lrc().into();
        content
    }

    fn time(&self, index: usize) -> Option<i64> {
        let base = self.lines.get(index)?.base?;
        Some((base + self.shifted).max(0))
    }

    fn lrc(&self) -> String {
        let lines = self.lines.iter().enumerate();
        lrc::written(lines.map(|(index, line)| (self.time(index), line.text.as_str())))
    }
}

/// Waktu di LRC hanya sampai seperseratus detik.
fn rounded(time_ms: i64) -> i64 {
    (time_ms.max(0) + 5) / 10 * 10
}

fn length(text: &str) -> usize {
    text.encode_utf16().count()
}

impl Sheet {
    // Seluruh isinya.

    /// Membuka lirik lain. Yang sebelumnya tidak bisa dikembalikan.
    pub fn open(&mut self, lrc: &str, origin: Origin) {
        self.now = Content::new(lrc, origin);
        self.before.clear();
        self.after.clear();
        self.changed();
    }

    /// Membuka lirik lain, yang bisa diurungkan seperti perubahan biasa. `false` berarti isinya sama,
    /// jadi hanya asalnya yang berganti.
    pub fn replace(&mut self, lrc: &str, origin: Origin) -> bool {
        let content = Content::new(lrc, origin);
        if *content.original == *self.lrc() {
            (self.now.origin, self.now.original) = (content.origin, content.original);
            self.version += 1;
            return false;
        }
        self.remember();
        self.now = content;
        true
    }

    /// Isinya sudah disimpan, jadi geseran semua baris dihitung lagi dari sini.
    pub fn settle(&mut self) {
        self.typing = false;
        for index in 0..self.now.lines.len() {
            self.now.lines[index].base = self.now.time(index);
        }
        self.now.shifted = 0;
    }

    pub fn lines(&self) -> &[Line] {
        &self.now.lines
    }

    /// Yang disimpan. Baris tanpa waktu dan tanpa teks tidak ikut.
    pub fn lrc(&self) -> String {
        self.now.lrc()
    }

    pub fn origin(&self) -> &Origin {
        &self.now.origin
    }

    /// Isinya belum diubah sejak dibuka.
    pub fn is_original(&self) -> bool {
        *self.now.original == *self.now.lrc()
    }

    /// Berganti setiap kali isinya atau asalnya berubah.
    pub fn version(&self) -> u64 {
        self.version
    }

    // Waktunya.

    pub fn time(&self, index: usize) -> Option<i64> {
        self.now.time(index)
    }

    /// Geseran semua baris sejak liriknya dibuka atau disimpan, dalam milidetik.
    pub fn shifted(&self) -> i64 {
        self.now.shifted
    }

    /// Menggeser waktu baris yang dipilih saja. Nilai negatif membuatnya muncul lebih cepat.
    pub fn shift(&mut self, change_ms: i64) {
        let Some(index) = self.now.selected else {
            return;
        };
        let Some(time) = self.time(index) else {
            return;
        };
        let wanted = rounded(time + change_ms);
        if wanted != time {
            self.remember();
            self.set_time(index, wanted);
        }
    }

    /// Menggeser waktu semua baris.
    pub fn shift_all(&mut self, change_ms: i64) {
        self.remember();
        self.now.shifted += change_ms;
    }

    /// Memberi waktu baru ke baris yang dipilih, lalu memilih baris berikutnya.
    pub fn stamp(&mut self, time_ms: i64) {
        let Some(index) = self.now.selected else {
            return;
        };
        self.remember();
        self.set_time(index, rounded(time_ms));
        self.now.selected = Some((index + 1).min(self.now.lines.len() - 1));
    }

    fn set_time(&mut self, index: usize, time_ms: i64) {
        self.now.lines[index].base = Some(time_ms - self.now.shifted);
    }

    // Baris yang dipilih.

    pub fn selected(&self) -> Option<usize> {
        self.now.selected
    }

    /// Tempat kursor teks di baris yang baru dipilih. `None` berarti di akhir teksnya.
    pub fn take_cursor(&mut self) -> Option<usize> {
        self.cursor.take()
    }

    pub fn select(&mut self, index: Option<usize>) {
        self.typing = false;
        self.cursor = None;
        self.now.selected = index.filter(|index| *index < self.now.lines.len());
    }

    /// Mengganti teks baris yang dipilih.
    pub fn type_text(&mut self, text: &str) {
        let Some(index) = self.now.selected else {
            return;
        };
        if self.now.lines[index].text == text {
            return;
        }
        if self.typing {
            self.version += 1;
        } else {
            self.remember();
            self.typing = true;
        }
        self.now.lines[index].text = text.to_string();
    }

    /// Memecah baris yang dipilih di letak itu. Waktunya tetap bersama awal teksnya.
    pub fn break_line(&mut self, at: usize) {
        let Some(index) = self.now.selected else {
            return;
        };
        self.remember();
        let line = &mut self.now.lines[index];
        if at == 0 && !line.text.is_empty() {
            self.now.lines.insert(index, Line::default());
        } else {
            let mut units = 0;
            let end = line.text.char_indices().find(|(_, letter)| {
                let is_past = units >= at;
                units += letter.len_utf16();
                is_past
            });
            let end = end.map_or(line.text.len(), |(end, _)| end);
            let text = line.text.split_off(end);
            self.now.lines.insert(index + 1, Line { base: None, text });
        }
        self.now.selected = Some(index + 1);
        self.cursor = Some(0);
    }

    /// Menyambung baris yang dipilih ke baris di atasnya. Di antara keduanya, yang kosong hilang
    /// bersama waktunya.
    pub fn join(&mut self) {
        let Some(above) = self.now.selected.and_then(|index| index.checked_sub(1)) else {
            return;
        };
        self.remember();
        let line = self.now.lines.remove(above + 1);
        let first = &mut self.now.lines[above];
        self.cursor = Some(length(&first.text));
        first.base = if first.text.is_empty() {
            line.base.or(first.base)
        } else {
            first.base.or(line.base)
        };
        first.text += &line.text;
        self.now.selected = Some(above);
    }

    /// Menambah baris kosong di bawah yang dipilih, atau di akhir.
    pub fn add(&mut self) {
        self.remember();
        let index = self.below();
        self.now.lines.insert(index, Line::default());
        self.now.selected = Some(index);
    }

    /// Menghapus baris yang dipilih, lalu memilih yang menggantikan tempatnya.
    pub fn delete(&mut self) {
        let Some(index) = self.now.selected else {
            return;
        };
        self.remember();
        self.now.lines.remove(index);
        let last = self.now.lines.len().checked_sub(1);
        self.now.selected = last.map(|last| index.min(last));
    }

    /// Menaruh beberapa baris di bawah yang dipilih, lalu memilih yang terakhir. Baris terpilih yang
    /// masih kosong digantikan.
    pub fn paste(&mut self, text: &str) {
        let pasted = Content::new(text, Origin::Pasted).lines;
        if pasted.is_empty() {
            return;
        }
        self.remember();
        let (mut index, shifted) = (self.below(), self.now.shifted);
        let chosen = self.now.selected;
        if let Some(chosen) = chosen.filter(|chosen| self.now.lines[*chosen] == Line::default()) {
            self.now.lines.remove(chosen);
            index = chosen;
        }
        self.now.selected = Some(index + pasted.len() - 1);
        let pasted = pasted.into_iter().map(|line| Line {
            base: line.base.map(|base| base - shifted),
            ..line
        });
        self.now.lines.splice(index..index, pasted);
    }

    fn below(&self) -> usize {
        let selected = self.now.selected;
        selected.map_or(self.now.lines.len(), |index| index + 1)
    }

    // Riwayatnya.

    /// Mencatat isi yang sekarang, tepat sebelum diubah.
    fn remember(&mut self) {
        if self.before.len() == MOST_UNDO {
            self.before.remove(0);
        }
        self.before.push(self.now.clone());
        self.after.clear();
        self.changed();
    }

    fn changed(&mut self) {
        self.typing = false;
        self.cursor = None;
        self.version += 1;
    }

    pub fn can_undo(&self) -> bool {
        !self.before.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.after.is_empty()
    }

    pub fn undo(&mut self) {
        if let Some(content) = self.before.pop() {
            self.after.push(mem::replace(&mut self.now, content));
            self.changed();
        }
    }

    pub fn redo(&mut self) {
        if let Some(content) = self.after.pop() {
            self.before.push(mem::replace(&mut self.now, content));
            self.changed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LRC: &str = "[00:01.00]satu\n[00:02.00]dua\n[00:05.00]\n[00:09.00]tiga";

    fn sheet(lrc: &str) -> Sheet {
        let mut sheet = Sheet::default();
        sheet.open(lrc, Origin::Saved);
        sheet
    }

    /// Lembar yang baris ke-`index`-nya dipilih.
    fn on(lrc: &str, index: usize) -> Sheet {
        let mut sheet = sheet(lrc);
        sheet.select(Some(index));
        sheet
    }

    #[test]
    fn shifting_one_line_leaves_the_others_alone() {
        let mut sheet = on(LRC, 1);
        sheet.shift(-100);
        assert_eq!(
            sheet.lrc(),
            "[00:01.00]satu\n[00:01.90]dua\n[00:05.00]\n[00:09.00]tiga"
        );
        assert_eq!(sheet.shifted(), 0);
        sheet.shift(-5_000);
        assert_eq!(sheet.time(1), Some(0), "tidak sampai sebelum lagunya");

        sheet.select(None);
        let version = sheet.version();
        sheet.shift(100);
        assert_eq!(sheet.version(), version, "tidak ada yang dipilih");
        let mut untimed = on("satu", 0);
        untimed.shift(100);
        assert_eq!(untimed.lrc(), "satu");
    }

    #[test]
    fn shifting_every_line_can_be_taken_back_exactly() {
        let lrc = "[00:00.20]a\nb\n[00:10.00]c";
        let mut sheet = sheet(lrc);
        sheet.shift_all(-500);
        assert_eq!(sheet.lrc(), "[00:00.00]a\nb\n[00:09.50]c");
        assert_eq!(sheet.shifted(), -500);
        sheet.shift_all(500);
        assert_eq!(sheet.lrc(), lrc);

        // Waktu yang diberikan sesudahnya tidak ikut tergeser.
        sheet.shift_all(300);
        sheet.select(Some(1));
        sheet.stamp(4_000);
        assert_eq!(sheet.lrc(), "[00:00.50]a\n[00:04.00]b\n[00:10.30]c");
        sheet.select(Some(1));
        sheet.shift(-100);
        assert_eq!(sheet.time(1), Some(3_900));
    }

    #[test]
    fn stamping_moves_on_to_the_next_line() {
        let mut sheet = on("satu\ndua\n[00:05.00]", 0);
        sheet.stamp(1_234);
        assert_eq!(sheet.lrc(), "[00:01.23]satu\ndua\n[00:05.00]");
        assert_eq!(sheet.selected(), Some(1));
        sheet.stamp(2_000);
        assert_eq!(sheet.selected(), Some(2), "jeda juga diberi waktu");
        sheet.stamp(3_000);
        assert_eq!(sheet.selected(), Some(2), "baris terakhir");
        assert_eq!(sheet.lrc(), "[00:01.23]satu\n[00:02.00]dua\n[00:03.00]");
    }

    #[test]
    fn a_line_is_split_where_the_cursor_is() {
        let mut sheet = on("[00:01.00]你好世界\n[00:05.00]b", 0);
        sheet.break_line(2);
        assert_eq!(sheet.lrc(), "[00:01.00]你好\n世界\n[00:05.00]b");
        assert_eq!(sheet.selected(), Some(1));
        assert_eq!(sheet.take_cursor(), Some(0));
        assert_eq!(sheet.take_cursor(), None);

        let mut sheet = on(LRC, 0);
        sheet.break_line(4);
        assert_eq!((sheet.lines().len(), sheet.selected()), (5, Some(1)));
        assert_eq!(sheet.lines()[1].text, "");
        assert_eq!(sheet.lrc(), LRC, "baris kosong tidak ikut disimpan");

        let mut sheet = on(LRC, 1);
        sheet.break_line(0);
        assert_eq!((sheet.lines().len(), sheet.selected()), (5, Some(2)));
        assert_eq!(sheet.lrc(), LRC, "waktunya tetap bersama teksnya");
    }

    #[test]
    fn a_line_can_be_joined_to_the_one_above() {
        let mut sheet = on("[00:01.00]你好\n[00:03.00]世界", 1);
        sheet.join();
        assert_eq!(sheet.lrc(), "[00:01.00]你好世界");
        assert_eq!((sheet.selected(), sheet.take_cursor()), (Some(0), Some(2)));
        let version = sheet.version();
        sheet.join();
        assert_eq!(sheet.version(), version, "tidak ada baris di atasnya");

        let mut sheet = on(LRC, 3);
        sheet.join();
        assert_eq!(
            sheet.lrc(),
            "[00:01.00]satu\n[00:02.00]dua\n[00:09.00]tiga",
            "jedanya dihapus"
        );
        assert_eq!((sheet.selected(), sheet.take_cursor()), (Some(2), Some(0)));

        let mut sheet = on(LRC, 2);
        sheet.join();
        assert_eq!(
            sheet.lrc(),
            "[00:01.00]satu\n[00:02.00]dua\n[00:09.00]tiga",
            "barisnya sendiri kosong"
        );
        assert_eq!((sheet.selected(), sheet.take_cursor()), (Some(1), Some(3)));
    }

    #[test]
    fn lines_can_be_added_and_deleted() {
        let mut sheet = on(LRC, 0);
        sheet.add();
        assert_eq!((sheet.lines().len(), sheet.selected()), (5, Some(1)));
        sheet.delete();
        assert_eq!((sheet.lrc().as_str(), sheet.selected()), (LRC, Some(1)));
        sheet.select(Some(3));
        sheet.delete();
        assert_eq!(sheet.selected(), Some(2), "yang terakhir dihapus");

        let mut empty = Sheet::default();
        empty.add();
        assert_eq!((empty.lines().len(), empty.selected()), (1, Some(0)));
        empty.delete();
        assert_eq!((empty.lines().len(), empty.selected()), (0, None));
        empty.delete();
    }

    #[test]
    fn typing_in_one_line_is_undone_at_once() {
        let mut sheet = on(LRC, 0);
        sheet.type_text("satu");
        assert!(!sheet.can_undo(), "teksnya sama");
        for text in ["satu!", "satu!!"] {
            sheet.type_text(text);
        }
        sheet.select(Some(1));
        sheet.type_text("DUA");
        let typed = sheet.lrc();

        sheet.undo();
        assert_eq!(
            sheet.lines()[..2]
                .iter()
                .map(|line| line.text.as_str())
                .collect::<Vec<_>>(),
            ["satu!!", "dua"]
        );
        assert_eq!(sheet.selected(), Some(1));
        sheet.undo();
        assert_eq!((sheet.lrc().as_str(), sheet.selected()), (LRC, Some(0)));
        assert!(!sheet.can_undo());
        sheet.undo();
        sheet.redo();
        sheet.redo();
        assert_eq!(sheet.lrc(), typed);
        assert!(!sheet.can_redo());

        sheet.undo();
        sheet.shift_all(100);
        assert!(!sheet.can_redo(), "ada perubahan lain");
    }

    #[test]
    fn only_replaced_lyrics_can_be_undone() {
        let mut sheet = on(LRC, 1);
        sheet.shift_all(100);
        sheet.replace("[ar:A]\n[00:03.00]lain\n\nlagi", Origin::Pasted);
        assert_eq!(sheet.lrc(), "[00:03.00]lain\nlagi");
        assert_eq!((sheet.selected(), sheet.shifted()), (None, 0));
        assert_eq!(*sheet.origin(), Origin::Pasted);
        assert!(sheet.is_original());
        sheet.undo();
        assert_eq!((sheet.origin(), sheet.shifted()), (&Origin::Saved, 100));
        assert!(!sheet.is_original(), "sudah digeser");
        sheet.undo();
        assert!(sheet.is_original());

        sheet.shift_all(100);
        sheet.open("lain", Origin::Saved);
        assert!(!sheet.can_undo() && !sheet.can_redo());
    }

    #[test]
    fn saved_lyrics_count_their_shift_from_there() {
        let mut sheet = on(LRC, 0);
        sheet.replace("[00:01.00]lain", Origin::Pasted);
        sheet.shift_all(300);
        sheet.settle();
        assert_eq!(sheet.lrc(), "[00:01.30]lain");
        assert_eq!((sheet.origin(), sheet.shifted()), (&Origin::Pasted, 0));
        assert!(!sheet.is_original());
        sheet.undo();
        assert_eq!(
            (sheet.lrc().as_str(), sheet.shifted()),
            ("[00:01.00]lain", 0)
        );
        sheet.settle();
        assert!(sheet.is_original(), "masih sama dengan yang ditempel");
    }

    #[test]
    fn the_same_lyrics_only_get_another_origin() {
        let mut sheet = on(LRC, 1);
        assert!(!sheet.replace(&format!("[ar:A]\n{LRC}\n"), Origin::Pasted));
        assert_eq!(
            (sheet.origin(), sheet.selected()),
            (&Origin::Pasted, Some(1))
        );
        assert!(sheet.is_original() && !sheet.can_undo());
        sheet.shift_all(100);
        assert!(sheet.replace(LRC, Origin::Saved));
        assert_eq!((sheet.selected(), sheet.can_undo()), (None, true));
    }

    #[test]
    fn pasted_lines_go_below_the_selected_one() {
        let mut sheet = on(LRC, 0);
        sheet.paste("[00:01.50]x\n\ny\n");
        assert_eq!(
            sheet.lrc(),
            "[00:01.00]satu\n[00:01.50]x\ny\n[00:02.00]dua\n[00:05.00]\n[00:09.00]tiga"
        );
        assert_eq!((sheet.selected(), sheet.take_cursor()), (Some(2), None));
        sheet.add();
        sheet.paste("z");
        assert_eq!(sheet.lines()[3].text, "z", "mengisi baris yang kosong");
        assert_eq!(sheet.lines().len(), 7);
        sheet.undo();
        sheet.undo();
        sheet.undo();
        assert_eq!(sheet.lrc(), LRC);
        let version = sheet.version();
        sheet.paste(" \n");
        assert_eq!(sheet.version(), version, "tidak ada isinya");
    }
}
