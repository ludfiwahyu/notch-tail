//! Arti lirik. Diterjemahkan di Mac ini oleh helper/translate.swift, lalu disimpan per lagu supaya
//! langsung tampil saat lagunya diputar lagi.

use std::collections::BTreeMap;
use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::{env, fs};

/// Status keluar helper bila paket bahasa terjemahan belum diunduh.
const NOT_INSTALLED: i32 = 2;

#[derive(Debug)]
pub enum Error {
    NotInstalled,
    Other(io::Error),
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Other(error)
    }
}

/// Melaporkan arti setiap baris lewat `report`, dari file `saved` bila sudah pernah diterjemahkan.
/// Arti kosong berarti barisnya tidak perlu diterjemahkan. Berhenti saat `report` mengembalikan
/// `false`; baris yang sudah selesai tetap tersimpan.
pub fn load(
    texts: &[String],
    target: &str,
    saved: &Path,
    report: impl FnMut(&str, &str) -> bool,
) -> Result<(), Error> {
    // Di dalam bundle, helper berada di folder yang sama dengan aplikasi.
    let mut helper = Command::new(env::current_exe()?.with_file_name("translate"));
    helper.arg(target);
    load_with(helper, texts, saved, report)
}

fn load_with(
    mut helper: Command,
    texts: &[String],
    saved: &Path,
    mut report: impl FnMut(&str, &str) -> bool,
) -> Result<(), Error> {
    // File yang tidak terbaca mungkin hasil edit pengguna, jadi jangan ditimpa.
    let mut meanings: BTreeMap<String, String> = match fs::read_to_string(saved) {
        Ok(text) => toml::from_str(&text).map_err(io::Error::other)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => BTreeMap::new(),
        Err(error) => return Err(error.into()),
    };
    let (known, missing): (Vec<_>, Vec<_>) =
        texts.iter().partition(|text| meanings.contains_key(*text));
    if !known.iter().all(|text| report(text, &meanings[*text])) || missing.is_empty() {
        return Ok(());
    }

    let mut helper = helper
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    // Helper membaca semua masukan sebelum mencetak, jadi keduanya tidak saling menunggu.
    let mut input = helper.stdin.take().expect("stdin adalah pipe");
    for text in &missing {
        writeln!(input, "{text}")?;
    }
    drop(input);

    let output = BufReader::new(helper.stdout.take().expect("stdout adalah pipe"));
    for (text, meaning) in missing.into_iter().zip(output.lines()) {
        // Teks dalam bahasa lain dikembalikan apa adanya.
        let meaning = Some(meaning?.trim().to_string()).filter(|meaning| meaning != text);
        let meaning = meanings
            .entry(text.clone())
            .insert_entry(meaning.unwrap_or_default());
        let wanted = report(text, meaning.get());
        save(&meanings, saved)?;
        if !wanted {
            helper.kill()?;
            helper.wait()?;
            return Ok(());
        }
    }
    let status = helper.wait()?;
    match status.code() {
        Some(0) => Ok(()),
        Some(NOT_INSTALLED) => Err(Error::NotInstalled),
        _ => Err(io::Error::other(status.to_string()).into()),
    }
}

fn save(meanings: &BTreeMap<String, String>, path: &Path) -> io::Result<()> {
    let text = toml::to_string(meanings).expect("peta teks bisa ditulis sebagai TOML");
    fs::create_dir_all(path.parent().expect("path file selalu punya folder"))?;
    fs::write(path, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pengganti helper: huruf kecil menjadi huruf besar.
    fn uppercase() -> Command {
        shell("tr a-z A-Z")
    }

    fn shell(script: &str) -> Command {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]);
        command
    }

    fn texts(texts: &[&str]) -> Vec<String> {
        texts.iter().map(|text| text.to_string()).collect()
    }

    /// File yang belum ada, di folder sementara milik tes `name`.
    fn saved(name: &str) -> std::path::PathBuf {
        let name = format!("notch-tail-meaning-{name}-{}", std::process::id());
        env::temp_dir().join(name).join("lagu.id.toml")
    }

    #[test]
    fn translates_once_and_remembers() {
        let saved = saved("once");
        let mut reported = Vec::new();
        let mut run = |helper, lines: &[&str]| {
            reported.clear();
            let report = |text: &str, meaning: &str| {
                reported.push(format!("{text}={meaning}"));
                true
            };
            load_with(helper, &texts(lines), &saved, report).unwrap();
            reported.clone()
        };
        assert_eq!(run(uppercase(), &["satu", "OH"]), ["satu=SATU", "OH="]);
        assert_eq!(
            run(shell("exit 1"), &["satu", "OH"]),
            ["satu=SATU", "OH="],
            "helper tidak dijalankan lagi"
        );
        assert_eq!(
            run(uppercase(), &["dua", "satu"]),
            ["satu=SATU", "dua=DUA"],
            "hanya baris baru yang diterjemahkan"
        );
        fs::remove_dir_all(saved.parent().unwrap()).unwrap();
    }

    #[test]
    fn stops_when_the_song_changes_but_keeps_finished_lines() {
        let saved = saved("stop");
        // `sleep` memastikan helper memang dihentikan, bukan ditunggu sampai selesai.
        let helper = shell("read a; echo A; echo B; exec sleep 30");
        let mut count = 0;
        let started = std::time::Instant::now();
        load_with(helper, &texts(&["a", "b", "c"]), &saved, |_, _| {
            count += 1;
            count < 2
        })
        .unwrap();
        assert!(started.elapsed().as_secs() < 5);
        let text = fs::read_to_string(&saved).unwrap();
        assert_eq!(text, "a = \"A\"\nb = \"B\"\n");
        fs::remove_dir_all(saved.parent().unwrap()).unwrap();
    }

    #[test]
    fn keeps_a_file_it_cannot_read() {
        let saved = saved("invalid");
        fs::create_dir_all(saved.parent().unwrap()).unwrap();
        fs::write(&saved, "a = \"diedit\nb = \"B\"\n").unwrap();
        let result = load_with(uppercase(), &texts(&["a"]), &saved, |_, _| true);
        assert!(matches!(result, Err(Error::Other(_))));
        let text = fs::read_to_string(&saved).unwrap();
        assert_eq!(text, "a = \"diedit\nb = \"B\"\n");
        fs::remove_dir_all(saved.parent().unwrap()).unwrap();
    }

    #[test]
    fn reports_a_missing_language_pack() {
        let load = |script| load_with(shell(script), &texts(&["a"]), &saved("error"), |_, _| true);
        assert!(matches!(
            load("cat > /dev/null; exit 2"),
            Err(Error::NotInstalled)
        ));
        assert!(matches!(
            load("cat > /dev/null; exit 1"),
            Err(Error::Other(_))
        ));
    }
}
