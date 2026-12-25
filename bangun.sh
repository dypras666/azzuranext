#!/bin/sh
# Membangun biner arm64 dan menjalankan semua uji. Letak alat yang khas di satu komputer boleh diisi di lokal/alat.sh.
# Yang dibutuhkan: Rust dengan sasaran aarch64-unknown-linux-musl, kompilator C untuk arm64 (ring, libwebp, mozjpeg), dan Node.
cd "$(dirname "$0")" || exit 1
[ -f lokal/alat.sh ] && . lokal/alat.sh
T=${CARGO_TARGET_DIR:-target} B=aarch64-unknown-linux-musl
(cargo build --release --target $B 2>&1 | grep -E "^(error|warning)|-->|Finished" | sed 's/^/arm64: /') &
cargo test 2>&1 | grep -E "^error|^warning: [^\`]|^ +-->|^test result|FAILED|panicked"
cargo build 2>&1 | grep -E "^error|-->"
P=$T/debug/azzuranext; [ -f "$P.exe" ] && P=$P.exe
[ -n "$FOLDER_UJI" ] && mkdir -p "$FOLDER_UJI"
timeout 60 node uji/uji.mjs "$P" 2>&1 | cut -c1-400 | tail -80
wait
ls -la "$T/$B/release/azzuranext"
