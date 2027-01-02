#!/bin/sh
# Membuat kedua file release untuk Windows di "target": installer dan zip versi portable.
# Butuh Inno Setup 6, dari `winget install JRSoftware.InnoSetup`. Letak lain diberikan lewat ISCC.
set -eu
cd "$(dirname "$0")/../../.."
package=apps/windows/package

cargo build --release -p notch-tail-windows

# Auto-update mengambil exe barunya dari zip ini, lihat src/features/update/mod.rs.
zip=target/notch-tail-windows-x64-portable.zip
rm -rf target/portable "$zip"
mkdir -p "target/portable/Notch Tail"
cp -R target/release/notch-tail.exe LICENSE "$package/notch-tail-data" "target/portable/Notch Tail/"
# Milik Windows, karena `tar` dari Git tidak bisa membuat zip.
"$SYSTEMROOT/System32/tar.exe" -a -cf "$zip" -C target/portable "Notch Tail"
rm -rf target/portable

# Dipasang hanya untuk pengguna ini, atau untuk semua pengguna seperti di mesin GitHub.
iscc=${ISCC:-"$LOCALAPPDATA/Programs/Inno Setup 6/ISCC.exe"}
if [ ! -e "$iscc" ]; then
    iscc="$PROGRAMFILES (x86)/Inno Setup 6/ISCC.exe"
fi
"$iscc" -Qp "$package/installer.iss"

echo "Selesai: $zip dan target/notch-tail-windows-x64-setup.exe"
