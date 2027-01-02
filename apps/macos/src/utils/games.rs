//! Mengenali permainan, dari kategorinya di App Store dan dari folder Steam.

use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSBundle, NSString, NSURL, ns_string};

/// Tempat Steam memasang permainan, yang sering tidak menuliskan kategorinya.
const LIBRARY: &str = "/steamapps/common/";

/// Aplikasi yang sedang dipakai adalah permainan.
pub fn is_playing() -> bool {
    let app = NSWorkspace::sharedWorkspace().frontmostApplication();
    app.and_then(|app| app.bundleURL())
        .is_some_and(|folder| is_game(&path(&folder), &category(&folder)))
}

fn is_game(folder: &str, category: &str) -> bool {
    category == "public.app-category.games"
        || category.ends_with("-games")
        || folder.to_lowercase().contains(LIBRARY)
}

fn path(folder: &NSURL) -> String {
    folder
        .path()
        .map_or_else(String::new, |path| path.to_string())
}

/// Kategori yang ditulis aplikasinya, misalnya `public.app-category.action-games`.
fn category(folder: &NSURL) -> String {
    let key = ns_string!("LSApplicationCategoryType");
    let bundle = NSBundle::bundleWithURL(folder);
    let category = bundle.and_then(|bundle| bundle.objectForInfoDictionaryKey(key));
    let category = category.and_then(|category| category.downcast::<NSString>().ok());
    category.map_or_else(String::new, |category| category.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn games_are_known_by_their_category_or_folder() {
        let steam = "/Users/a/Library/Application Support/Steam/steamapps/common/dota 2/dota.app";
        for (folder, category, game) in [
            (
                "/Applications/Catur.app",
                "public.app-category.board-games",
                true,
            ),
            ("/Applications/Lain.app", "public.app-category.games", true),
            (steam, "", true),
            (
                "/Applications/Music.app",
                "public.app-category.music",
                false,
            ),
            ("/Applications/Steam.app", "", false),
        ] {
            assert_eq!(is_game(folder, category), game, "{folder}");
        }
    }
}
