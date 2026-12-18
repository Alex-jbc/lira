#!/usr/bin/env bash
# Genera medios de prueba reproducibles (tonos cortos con metadatos).
# Requiere ffmpeg. Uso: scripts/make-fixtures.sh [directorio]
set -euo pipefail

out="${1:-/tmp/opencode/lira-fixtures}"
mkdir -p "$out"

echo "Generando en $out"

# Carátula sintética (600x600) para probar extracción de portadas.
ffmpeg -y -loglevel error -f lavfi -i "color=c=0xB4643C:s=600x600:d=1" \
  -frames:v 1 "$out/cover.png"

common=(
  -metadata title="From The Start"
  -metadata artist="Laufey"
  -metadata album="Bewitched"
  -metadata track="1"
  -metadata date="2023"
  -metadata comment="Fixtures de Lira"
)

# MP3 con carátula embebida (ID3v2.3).
ffmpeg -y -loglevel error \
  -f lavfi -i "sine=frequency=440:duration=12" -i "$out/cover.png" \
  -map 0:a -map 1:v -c:a libmp3lame -b:a 128k -c:v png \
  -id3v2_version 3 -metadata:s:v title="Album cover" \
  -metadata:s:v comment="Cover (front)" "${common[@]}" \
  "$out/01 - From The Start.mp3"

# FLAC con carátula adjunta.
ffmpeg -y -loglevel error \
  -f lavfi -i "sine=frequency=523:duration=10" -i "$out/cover.png" \
  -map 0:a -map 1:v -c:a flac -c:v png -disposition:v attached_pic \
  "${common[@]}" -metadata title="Segunda pista" \
  "$out/02 - Segunda pista.flac"

# Ogg Vorbis, sin carátula.
ffmpeg -y -loglevel error -f lavfi -i "sine=frequency=330:duration=8" \
  -c:a libvorbis -q:a 4 "${common[@]}" -metadata title="Tercera pista" \
  "$out/03 - Tercera pista.ogg"

# Ogg Opus.
ffmpeg -y -loglevel error -f lavfi -i "sine=frequency=660:duration=8" \
  -c:a libopus -b:a 96k "${common[@]}" -metadata title="Cuarta pista" \
  "$out/04 - Cuarta pista.opus"

# WAV sin metadatos (ruta de archivos incompletos).
ffmpeg -y -loglevel error -f lavfi -i "sine=frequency=220:duration=6" \
  -c:a pcm_s16le "$out/05 - Sin metadatos.wav"

# MP4 con audio AAC (contenedor con pista de audio compatible).
ffmpeg -y -loglevel error -f lavfi -i "sine=frequency=784:duration=8" \
  -c:a aac -b:a 128k "${common[@]}" -metadata title="Sexta pista" \
  "$out/06 - Sexta pista.m4a"

# Archivo corrupto para comprobar el manejo de errores.
head -c 4096 /dev/urandom > "$out/07 - Corrupto.mp3"

# Letra LRC asociada a la primera pista (para el modo karaoke).
cat > "$out/01 - From The Start.lrc" <<'LRC'
[ti:From The Start]
[ar:Laufey]
[al:Bewitched]
[00:00.50]Don't you notice how
[00:03.00]I get quiet when there's no one else around?
[00:06.00]Me and you and awkward silence
[00:09.00]Don't you dare look at me that way
LRC

ls -lh "$out"
