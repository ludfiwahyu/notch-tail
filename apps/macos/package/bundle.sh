#!/bin/sh
# Membuat "target/Notch Tail.app".
set -eu
cd "$(dirname "$0")/../../.."
package=apps/macos/package

cargo build --release -p notch-tail-macos
swiftc -O -parse-as-library "$package/helper/translate.swift" -o target/release/translate
swiftc -O -parse-as-library -emit-library "$package/helper/now_playing.swift" \
    -o target/release/libnow_playing.dylib

app="target/Notch Tail.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$package/Info.plist" "$app/Contents/"
cp "$package/icon.icns" LICENSE "$app/Contents/Resources/"
# `install` mengganti file, bukan menimpa isinya, jadi aplikasi yang sedang berjalan tidak rusak.
install target/release/notch-tail target/release/translate target/release/libnow_playing.dylib \
    "$app/Contents/MacOS/"
# Tanda tangan ad-hoc. macOS mengaitkan izin Automation dengan tanda tangan ini.
codesign --force --sign - "$app/Contents/MacOS/translate" "$app/Contents/MacOS/libnow_playing.dylib"
codesign --force --sign - "$app"

echo "Selesai: $app"
