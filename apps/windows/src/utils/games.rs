//! Mengenali permainan, dari daftar milik Windows dan dari folder toko permainan.

use std::path::Path;

use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_SZ, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW,
};
use windows::core::{HSTRING, Owned, PCWSTR, PWSTR, w};

/// Permainan yang pernah dijalankan dan dikenali Windows, atau ditandai pengguna di Game Bar.
const KNOWN: &str = r"System\GameConfigStore\Children";
/// Tempat Steam dan aplikasi Xbox memasang permainan.
const LIBRARIES: [&str; 2] = [r"\steamapps\common\", r"\xboxgames\"];
/// Nama kunci paling panjang di registry, dengan nol penutupnya.
const NAME: usize = 256;
const PATH: usize = 1024;

/// Program itu sebuah permainan.
pub fn is_game(program: &Path) -> bool {
    let program = program.to_string_lossy().to_lowercase();
    LIBRARIES.iter().any(|folder| program.contains(folder))
        || known(&KNOWN.into()).any(|game| game == program)
}

/// Program setiap permainan di daftar itu, dengan huruf kecil.
fn known(list: &HSTRING) -> impl Iterator<Item = String> + use<> {
    let mut key = HKEY::default();
    // SAFETY: `key` hidup selama ditulis, dan dilepas oleh Owned. Gagal berarti daftarnya tidak ada.
    let key = unsafe {
        let opened = RegOpenKeyExW(HKEY_CURRENT_USER, list, None, KEY_READ, &mut key);
        opened.is_ok().then(|| Owned::new(key))
    };
    key.into_iter()
        .flat_map(|key| (0..).map_while(move |index| Some(program(*key, &name(*key, index)?))))
        .flatten()
}

/// Nama kunci ke-`index` di dalam `list`, dengan nol penutupnya.
fn name(list: HKEY, index: u32) -> Option<[u16; NAME]> {
    let mut name = [0; NAME];
    let mut length = name.len() as u32;
    let text = PWSTR(name.as_mut_ptr());
    // SAFETY: panjang `name` ikut dikirim. Gagal setelah kunci yang terakhir.
    unsafe { RegEnumKeyExW(list, index, Some(text), &mut length, None, None, None, None) }
        .is_ok()
        .then_some(name)
}

fn program(list: HKEY, game: &[u16; NAME]) -> Option<String> {
    let mut path = [0u16; PATH];
    let mut size = size_of_val(&path) as u32;
    // SAFETY: `game` diakhiri nol, dan ukuran `path` ikut dikirim.
    let read = unsafe {
        RegGetValueW(
            list,
            PCWSTR(game.as_ptr()),
            w!("MatchedExeFullPath"),
            RRF_RT_REG_SZ,
            None,
            Some(path.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    let length = path.iter().position(|unit| *unit == 0)?;
    let path = String::from_utf16_lossy(&path[..length]);
    (read.is_ok() && !path.is_empty()).then(|| path.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Registry::{REG_SZ, RegDeleteTreeW, RegSetKeyValueW};

    #[test]
    fn games_from_a_store_are_known_by_their_folder() {
        for (program, game) in [
            (
                r"D:\SteamLibrary\steamapps\common\dota 2 beta\dota2.exe",
                true,
            ),
            (r"C:\XboxGames\Forza\Content\forza.exe", true),
            (r"C:\Program Files (x86)\Steam\steam.exe", false),
            (r"C:\Windows\explorer.exe", false),
        ] {
            assert_eq!(is_game(Path::new(program)), game, "{program}");
        }
    }

    #[test]
    fn the_list_of_windows_is_read_completely() {
        let folder = format!(r"Software\NotchTail-game-{}", std::process::id());
        let list = HSTRING::from(&folder);
        assert_eq!(known(&list).count(), 0, "daftarnya belum ada");
        let write = |game: &str, name: PCWSTR, value: &str| {
            let (key, value) = (format!(r"{folder}\{game}"), HSTRING::from(value));
            let size = (value.len() + 1) * size_of::<u16>();
            // SAFETY: panjangnya termasuk nol penutup, yang selalu dimiliki HSTRING.
            let written = unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    &HSTRING::from(key),
                    name,
                    REG_SZ.0,
                    Some(value.as_ptr().cast()),
                    size as u32,
                )
            };
            written.ok().unwrap();
        };
        write("1", w!("MatchedExeFullPath"), r"C:\Main\Satu.exe");
        write("2", w!("Lainnya"), "tanpa program");
        write("3", w!("MatchedExeFullPath"), r"C:\Main\Tiga.exe");
        let found: Vec<_> = known(&list).collect();
        // SAFETY: kunci ini hanya dibuat oleh tes ini.
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &list) }
            .ok()
            .unwrap();
        assert_eq!(found, [r"c:\main\satu.exe", r"c:\main\tiga.exe"]);
    }
}
