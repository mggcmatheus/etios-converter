#!/bin/bash
# Baixa o ffmpeg estático (com libmp3lame) e o coloca em src-tauri/binaries/
# com o nome que o Tauri exige para sidecar: ffmpeg-<target-triple>.
# Licença do build: GPLv3 (veja binaries/GPLv3.txt).
set -euo pipefail

RAIZ="$(cd "$(dirname "$0")/.." && pwd)"
DESTINO="$RAIZ/src-tauri/binaries"
URL="https://johnvansickle.com/ffmpeg/releases/ffmpeg-release-amd64-static.tar.xz"
TRIPLE="x86_64-unknown-linux-gnu"

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

curl -fL -o "$TMP/ffmpeg.tar.xz" "$URL"
curl -fsL -o "$TMP/ffmpeg.tar.xz.md5" "$URL.md5"
(cd "$TMP" && echo "$(cut -d' ' -f1 ffmpeg.tar.xz.md5)  ffmpeg.tar.xz" | md5sum -c -)

mkdir -p "$DESTINO"
tar -xJf "$TMP/ffmpeg.tar.xz" -C "$TMP" --wildcards '*/ffmpeg' '*/GPLv3.txt' --strip-components=1
install -m 755 "$TMP/ffmpeg" "$DESTINO/ffmpeg-$TRIPLE"
cp "$TMP/GPLv3.txt" "$DESTINO/GPLv3.txt"
echo "ffmpeg instalado em $DESTINO/ffmpeg-$TRIPLE"
