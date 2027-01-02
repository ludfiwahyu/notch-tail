//! Membagikan lewat jendela Bagikan milik Windows, yang juga mengirim ke perangkat di sekitar.

use std::path::Path;
use std::sync::mpsc::{self, Receiver};
use std::thread;

pub use windows::ApplicationModel::DataTransfer::DataPackage as Package;
use windows::ApplicationModel::DataTransfer::{DataRequestedEventArgs, DataTransferManager};
use windows::Foundation::{TypedEventHandler, Uri};
use windows::Storage::{IStorageItem, StorageFile, StorageFolder};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::IDataTransferManagerInterop;
use windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
use windows::core::{HSTRING, Interface, Result, factory, init_mta};
use windows_collections::IIterable;

use super::Item;

/// Jendela Bagikan yang sedang terbuka. Isinya baru diminta Windows setelah jendelanya tampil, jadi
/// nilainya disimpan sampai yang berikutnya dibuka.
pub struct Sharing {
    manager: DataTransferManager,
    handler: i64,
}

impl Sharing {
    /// `window` adalah jendela milik aplikasi ini, tempat jendela Bagikan ditampilkan.
    pub fn open(window: HWND, package: Package) -> Result<Self> {
        let interop = factory::<DataTransferManager, IDataTransferManagerInterop>()?;
        // SAFETY: jendelanya milik aplikasi ini.
        let manager: DataTransferManager = unsafe { interop.GetForWindow(window)? };
        let handler = TypedEventHandler::<DataTransferManager, DataRequestedEventArgs>::new(
            move |_, event| event.ok()?.Request()?.SetData(&package),
        );
        let handler = manager.DataRequested(&handler)?;
        let sharing = Self { manager, handler };
        // SAFETY: sama seperti di atas. Windows hanya menampilkannya untuk jendela yang paling depan.
        unsafe {
            let _ = SetForegroundWindow(window);
            interop.ShowShareUIForWindow(window)?;
        }
        Ok(sharing)
    }
}

impl Drop for Sharing {
    fn drop(&mut self) {
        // Gagal hanya bila Windows sudah melepasnya.
        let _ = self.manager.RemoveDataRequested(self.handler);
    }
}

/// Menyiapkan isinya di thread lain, karena bisa lama untuk file di jaringan. Tidak mengirim apa pun
/// bila ada yang tidak bisa dibagikan.
pub fn prepare(items: Vec<Item>) -> Receiver<Package> {
    let (sender, package) = mpsc::channel();
    thread::spawn(move || {
        let prepared = init_mta().and_then(|_apartment| self::package(&items));
        match prepared {
            // Gagal hanya bila yang lain sudah dibagikan setelah ini.
            Ok(package) => drop(sender.send(package)),
            Err(error) => eprintln!("isi rak gagal dibagikan: {error}"),
        }
    });
    package
}

fn package(items: &[Item]) -> Result<Package> {
    let package = Package::new()?;
    let title = items.first().map_or_else(String::new, Item::name);
    package.Properties()?.SetTitle(&HSTRING::from(title))?;
    let files = items.iter().filter_map(Item::path);
    let files = files.map(|path| stored(path).map(Some));
    let files = files.collect::<Result<Vec<_>>>()?;
    if !files.is_empty() {
        package.SetStorageItemsReadOnly(&IIterable::from_marshaled(files)?)?;
    }
    let words: Vec<_> = items
        .iter()
        .filter_map(|item| match item {
            Item::File { .. } => None,
            Item::Link { url: text } | Item::Text { text } => Some(&**text),
        })
        .collect();
    if let [Item::Link { url }] = items
        && let Ok(address) = Uri::CreateUri(&HSTRING::from(url))
    {
        package.SetWebLink(&address)?;
    } else if !words.is_empty() {
        package.SetText(&HSTRING::from(words.join("\n")))?;
    }
    Ok(package)
}

fn stored(path: &Path) -> Result<IStorageItem> {
    let address = HSTRING::from(path);
    if path.is_dir() {
        let folder = StorageFolder::GetFolderFromPathAsync(&address)?;
        folder.join()?.cast()
    } else {
        StorageFile::GetFileFromPathAsync(&address)?.join()?.cast()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::shelf::data::file;
    use std::fs;
    use windows::ApplicationModel::DataTransfer::StandardDataFormats;
    use windows::core::init_mta;

    #[test]
    fn everything_in_the_shelf_can_be_shared() {
        init_mta().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (note, folder) = (dir.path().join("今天.txt"), dir.path().join("folder"));
        fs::write(&note, "isi").unwrap();
        fs::create_dir(&folder).unwrap();
        let view = |items: &[Item]| package(items).unwrap().GetView().unwrap();
        let files = view(&[file(note), file(folder)]);
        let count = files.GetStorageItemsAsync().unwrap().join().unwrap();
        assert_eq!(count.Size().unwrap(), 2);
        assert_eq!(files.Properties().unwrap().Title().unwrap(), "今天.txt");

        let url = "https://example.com/";
        let link = view(&[Item::Link { url: url.into() }]);
        let address = link.GetWebLinkAsync().unwrap().join().unwrap();
        assert_eq!(address.AbsoluteUri().unwrap(), url);

        let several = [
            Item::Link { url: url.into() },
            Item::Text { text: "dua".into() },
        ];
        let text = view(&several).GetTextAsync().unwrap().join().unwrap();
        assert_eq!(text, "https://example.com/\ndua");
        let missing = file(dir.path().join("tidak-ada.txt"));
        assert!(package(&[missing]).is_err());
        assert!(
            !link
                .Contains(&StandardDataFormats::StorageItems().unwrap())
                .unwrap()
        );
    }
}
