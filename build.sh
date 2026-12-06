#!/usr/bin/env bash
# Linux'tan Windows icin capraz derleme (mingw-w64 gerekir):
#   sudo apt install gcc-mingw-w64-x86-64 && rustup target add x86_64-pc-windows-gnu
set -euo pipefail
cd "$(dirname "$0")"
T=x86_64-pc-windows-gnu
cargo build -p rusttb-xaml --release --target $T
RUSTTB_XAML_DLL="$PWD/target/$T/release/rusttb_xaml.dll" cargo build -p rusttb --release --target $T
mkdir -p dist && cp "target/$T/release/rusttb.exe" dist/RustTB.exe
echo "Hazir: dist/RustTB.exe"
