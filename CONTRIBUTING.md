# Aturan commit, branch, dan release

Berlaku untuk semua developer Notch Tail, juga saat kodenya ditulis dengan bantuan AI.

## Commit

1. Setiap commit hanya memuat satu nama, yaitu orang yang membuat commit-nya, sebagai author dan committer.
2. Pesan commit dan deskripsi PR tidak berisi `Co-Authored-By`, `Generated with`, atau nama alat bantu. GitHub menampilkan nama di baris itu sebagai kontributor, padahal bukan developer.
3. Claude Code menambahkan baris itu sendiri. Matikan sekali saja di `~/.claude/settings.json`:

   ```json
   { "attribution": { "commit": "", "pr": "" } }
   ```

Periksa sebelum push. Perintah ini tidak boleh menampilkan apa pun:

```sh
git log origin/dev.. --oneline -i --grep='co-authored-by' --grep='generated with'
```

## Branch

Kode berjalan satu arah: branch feature, lalu `dev`, lalu `main`.

| Branch | Isinya | Boleh masuk setelah |
| --- | --- | --- |
| Branch feature | Satu perubahan, dimulai dari `dev` | Kapan saja |
| `dev` | Calon release berikutnya | CI branch feature-nya hijau |
| `main` | Yang dipakai pengguna | Semua developer memastikan `dev` aman |

1. Buat branch dari `dev`, kerjakan, jalankan [tes dan clippy](README.md#build), lalu push.
2. Tunggu CI hijau di kedua platform. Tes untuk macOS tidak bisa dijalankan di Windows, dan sebaliknya, jadi CI adalah satu-satunya pemeriksaan yang lengkap.
3. Gabungkan ke `dev`, lalu tunggu CI-nya hijau lagi.
4. Setiap developer mencoba hasil build `dev`. Unduh dari tab **Actions**, di bagian **Artifacts** pada build terakhir branch itu.
5. Buka PR dari `dev` ke `main`. Setiap developer menekan **Approve** setelah mencobanya. Gabungkan setelah semuanya setuju.

Jangan push langsung ke `main`. Jangan force push ke `dev` atau `main` tanpa persetujuan semua developer.

## Release

Setiap PR yang digabungkan ke `main` langsung menjadi release, kecuali bila hanya mengubah file `.md` atau folder `docs/`.

- **Nomor versi naik sendiri.** Dua angka pertama diambil dari `version` di `Cargo.toml`, dan angka terakhir dari nomor urut CI. Ubah `Cargo.toml` hanya untuk menaikkan dua angka pertama.
- **Isinya tiga file:** installer dan zip portable untuk Windows, serta dmg untuk macOS.
- **File versi lama dihapus** dari GitHub. Halaman dan tag-nya tetap ada.
- **Pengguna menerimanya sendiri** dalam beberapa jam, kecuali yang memakai versi portable.

Aplikasi tidak pernah turun ke versi yang lebih lama. Release yang bermasalah diperbaiki dengan release baru, lewat urutan branch yang sama.
