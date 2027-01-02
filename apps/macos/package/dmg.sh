#!/bin/sh
# Membuat dmg berisi aplikasinya dan pintasan ke /Applications, tempat aplikasinya diseret.
# dmg.sh <bundle> <dmg>
set -eu
app=$1 dmg=$2

content=$(mktemp -d)
trap 'rm -rf "$content"' EXIT
ditto "$app" "$content/Notch Tail.app"
ln -s /Applications "$content/Applications"

# Kadang gagal dengan "Resource busy", karena macOS sedang memeriksa isinya.
attempt=1
until hdiutil create -ov -volname "Notch Tail" -srcfolder "$content" -format UDZO "$dmg"; do
    if [ "$attempt" = 5 ]; then
        exit 1
    fi
    attempt=$((attempt + 1))
    sleep 3
done

echo "Selesai: $dmg"
