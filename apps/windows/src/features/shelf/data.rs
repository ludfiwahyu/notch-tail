//! Mengubah isi rak menjadi isi yang dikenal aplikasi lain, dan sebaliknya.

use std::path::{Path, PathBuf};

use windows::Win32::System::Com::{CoTaskMemFree, IDataObject};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    BHID_DataObject, CFSTR_INETURLW, DragQueryFileW, HDROP, SHCreateDataObject,
    SHCreateShellItemArrayFromIDLists, SHParseDisplayName,
};
use windows::core::{HSTRING, Result};

use super::{Item, TRACKER};
use crate::utils::ole;

/// Isi itu bisa dititipkan.
pub fn is_accepted(data: &IDataObject) -> bool {
    [ole::FILES, links(), ole::TEXT]
        .into_iter()
        .any(|format| ole::has(data, format))
}

/// Isinya dibaca sebagai file, lalu tautan, lalu teks.
pub fn read(data: &IDataObject) -> Vec<Item> {
    let files = ole::with(data, ole::FILES, |memory| files(HDROP(memory.0)));
    let files = files.unwrap_or_default();
    if !files.is_empty() {
        return files.into_iter().map(file).collect();
    }
    let link = ole::text(data, links()).filter(|url| !url.trim().is_empty());
    let item = match link {
        Some(url) => Some(Item::Link {
            url: url.trim().to_string(),
        }),
        None => ole::text(data, ole::TEXT).and_then(|text| Item::from_text(&text)),
    };
    item.into_iter().collect()
}

pub fn file(path: PathBuf) -> Item {
    let bookmark = (TRACKER.mark)(&path);
    Item::File { path, bookmark }
}

/// Isi yang siap diterima aplikasi lain. Tautan dan teks digabung, satu di setiap baris.
pub fn write(items: &[Item]) -> Result<IDataObject> {
    let paths = items.iter().filter_map(Item::path);
    // File yang baru saja dihapus dilewati.
    let addresses: Vec<_> = paths.filter_map(|path| Address::of(path).ok()).collect();
    let pointers: Vec<_> = addresses
        .iter()
        .map(|address| address.0.cast_const())
        .collect();
    // SAFETY: semua alamatnya hidup selama fungsinya berjalan, dan disalin olehnya.
    let data: IDataObject = unsafe {
        if pointers.is_empty() {
            SHCreateDataObject(None, None, None)?
        } else {
            // Filenya boleh berada di folder yang berbeda.
            SHCreateShellItemArrayFromIDLists(&pointers)?.BindToHandler(None, &BHID_DataObject)?
        }
    };
    let words: Vec<_> = items
        .iter()
        .filter_map(|item| match item {
            Item::File { .. } => None,
            Item::Link { url: text } | Item::Text { text } => Some(&**text),
        })
        .collect();
    if !words.is_empty() {
        ole::set(&data, ole::TEXT, &ole::encode(&words.join("\r\n")))?;
    }
    if let [Item::Link { url }] = items {
        ole::set(&data, links(), &ole::encode(url))?;
    }
    Ok(data)
}

fn links() -> u16 {
    ole::format(CFSTR_INETURLW)
}

fn files(list: HDROP) -> Vec<PathBuf> {
    // SAFETY: daftarnya ada selama fungsi ini berjalan, dan setiap nama punya tempat untuk nol
    // penutupnya.
    unsafe {
        let count = DragQueryFileW(list, u32::MAX, None);
        let name = |index| {
            let mut name = vec![0; DragQueryFileW(list, index, None) as usize + 1];
            let length = DragQueryFileW(list, index, Some(&mut name)) as usize;
            PathBuf::from(HSTRING::from_wide(&name[..length]).to_os_string())
        };
        (0..count).map(name).collect()
    }
}

/// Alamat file menurut File Explorer.
pub struct Address(pub *mut ITEMIDLIST);

impl Address {
    pub fn of(path: &Path) -> Result<Self> {
        let mut address = std::ptr::null_mut();
        // SAFETY: `address` hidup selama ditulis, dan dilepas oleh Drop.
        unsafe { SHParseDisplayName(&HSTRING::from(path), None, &mut address, 0, None)? };
        Ok(Self(address))
    }
}

impl Drop for Address {
    fn drop(&mut self) {
        // SAFETY: dibuat oleh SHParseDisplayName, dan tidak dipakai lagi.
        unsafe { CoTaskMemFree(Some(self.0.cast_const().cast())) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use windows::core::init_sta;

    fn names(items: &[Item]) -> Vec<String> {
        items.iter().map(Item::name).collect()
    }

    #[test]
    fn files_from_several_folders_survive_a_round_trip() {
        let _apartment = init_sta().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("今天 的");
        fs::create_dir(&folder).unwrap();
        let paths = [dir.path().join("a & b.txt"), folder.join("c.txt"), folder];
        for path in &paths[..2] {
            fs::write(path, "isi").unwrap();
        }
        let items: Vec<_> = paths.iter().cloned().map(file).collect();
        let data = write(&items).unwrap();
        assert!(is_accepted(&data));
        assert_eq!(names(&read(&data)), names(&items));
    }

    #[test]
    fn links_and_text_survive_a_round_trip() {
        let _apartment = init_sta().unwrap();
        for item in [
            Item::Link {
                url: "https://example.com/a?b=c".into(),
            },
            Item::Text {
                text: "今天 satu\r\ndua".into(),
            },
        ] {
            let data = write(std::slice::from_ref(&item)).unwrap();
            assert!(is_accepted(&data));
            assert_eq!(read(&data), [item]);
        }
        let empty = write(&[]).unwrap();
        assert!(!is_accepted(&empty) && read(&empty).is_empty());
    }

    #[test]
    fn several_links_become_lines_of_text() {
        let _apartment = init_sta().unwrap();
        let link = |url: &str| Item::Link { url: url.into() };
        let data = write(&[link("https://a.id"), link("https://b.id")]).unwrap();
        let text = ole::text(&data, ole::TEXT).unwrap();
        assert_eq!(text, "https://a.id\r\nhttps://b.id");
    }
}
