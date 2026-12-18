#!/usr/bin/env bash
# Compila y prueba Lira dentro del SDK de GNOME, sin privilegios de root.
#
# Uso:
#   scripts/cargo-sdk.sh              # cargo check
#   scripts/cargo-sdk.sh test         # cargo test
#   scripts/cargo-sdk.sh clippy --all-targets
#
# Requiere: flatpak, org.gnome.Sdk//50 y Rust instalado con rustup en ~/.cargo.
# El binario resultante se ejecuta en el host (mismas versiones de GTK y
# GStreamer ABI-compatibles). Para desarrollo nativo, instala los -devel con dnf.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cargo_cmd="${*:-check}"

extra_fs=()
if [ -n "${LIRA_FS:-}" ]; then
  extra_fs+=(--filesystem="$LIRA_FS")
fi

exec flatpak run --command=sh \
  --filesystem="$root" \
  --filesystem="$HOME/.cargo" \
  --filesystem="$HOME/.rustup" \
  "${extra_fs[@]}" \
  --share=network \
  org.gnome.Sdk//50 -c "
    export PATH=\"$HOME/.cargo/bin:\$PATH\"
    export CARGO_HOME=\"$HOME/.cargo\"
    export RUSTUP_HOME=\"$HOME/.rustup\"
    cd \"$root\"
    cargo $cargo_cmd
  "
