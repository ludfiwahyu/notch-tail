#!/bin/bash
# Menjalankan tes di CI. Yang gagal juga ditulis sebagai catatan di halaman hasilnya, karena lognya
# hanya terbuka bagi yang login.
# test.sh <pilihan cargo test>
set -euo pipefail

log=$(mktemp)
if cargo test --locked --no-fail-fast "$@" 2>&1 | tee "$log"; then
    exit
fi
# Satu catatan untuk setiap tes. Di dalam catatan, baris baru ditulis %0A.
awk '
    function finish() {
        gsub(/:/, "%3A", name)
        if (name != "") print "::error title=" name "::" text
        name = text = ""
    }
    # Cargo menulisnya dengan warna.
    { gsub(/\r|\033\[[0-9;]*m/, ""); gsub(/%/, "%25"); last[NR % 13] = $0 }
    /^---- .* stdout ----$/ { finish(); name = $2; next }
    /^failures:$/ { finish(); next }
    # Kalau programnya berhenti mendadak, tidak ada daftar tes yang gagal: hanya pesan terakhirnya.
    name == "" && /^thread .* panicked at / { name = $2 }
    /^error/ {
        finish(); name = "cargo test"
        for (i = NR - 12; i < NR; i++) text = text last[i % 13] "%0A"
    }
    name != "" { text = text $0 "%0A" }
    END { finish() }
' "$log"
exit 1
