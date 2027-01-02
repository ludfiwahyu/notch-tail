//! Letak semua yang disimpan aplikasi ini: di folder milik pengguna, atau di sebelah programnya
//! untuk versi portable.

use std::path::{Path, PathBuf};

/// Folder di sebelah program yang membuatnya portable.
pub const PORTABLE: &str = "notch-tail-data";

#[derive(Clone, Debug, PartialEq)]
pub struct Folders {
    /// Berisi pengaturan dan isi rak.
    config: PathBuf,
    /// Lirik dan artinya.
    pub cache: PathBuf,
    pub is_portable: bool,
}

impl Folders {
    /// Folder milik pengguna.
    pub fn new(config: PathBuf, cache: PathBuf) -> Self {
        Self {
            config,
            cache,
            is_portable: false,
        }
    }

    /// Folder di sebelah `app`, yang hanya dimiliki versi portable.
    pub fn beside(app: &Path) -> Option<Self> {
        let data = app.with_file_name(PORTABLE);
        data.is_dir().then(|| Self {
            cache: data.join("cache"),
            config: data,
            is_portable: true,
        })
    }

    pub fn settings(&self) -> PathBuf {
        self.config.join("settings.toml")
    }

    pub fn shelf(&self) -> PathBuf {
        self.config.join("shelf.toml")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_folder_beside_the_app_keeps_everything() {
        let dir = tempfile::tempdir().unwrap();
        let (app, data) = (dir.path().join("notch-tail"), dir.path().join(PORTABLE));
        assert_eq!(Folders::beside(&app), None);
        fs::write(&data, "").unwrap();
        assert_eq!(Folders::beside(&app), None, "bukan folder");
        fs::remove_file(&data).unwrap();
        fs::create_dir(&data).unwrap();
        let portable = Folders::beside(&app).unwrap();
        assert!(portable.is_portable);
        for path in [portable.settings(), portable.shelf(), portable.cache] {
            assert_eq!(path.parent(), Some(&*data));
        }
    }

    #[test]
    fn the_users_own_folders_are_not_portable() {
        let folders = Folders::new("config".into(), "cache".into());
        assert!(!folders.is_portable);
        assert_eq!(folders.settings(), Path::new("config/settings.toml"));
        assert_eq!(folders.shelf(), Path::new("config/shelf.toml"));
    }
}
