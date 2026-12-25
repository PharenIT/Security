#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
: "${MINGW_ROOT:?set to the official LLVM-MinGW directory}"
: "${NSIS_ROOT:?set to the NSIS directory that holds bin and share}"
export PATH="$MINGW_ROOT/bin:$PATH"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER=x86_64-w64-mingw32-clang
export CC_x86_64_pc_windows_gnullvm=x86_64-w64-mingw32-clang
export AR_x86_64_pc_windows_gnullvm=x86_64-w64-mingw32-ar
python3 scripts/prepare-scanners.py windows
cargo build --locked --release --target x86_64-pc-windows-gnullvm -p pharen-security
mkdir -p bundles/windows
cp target/x86_64-pc-windows-gnullvm/release/pharen-security.exe target/x86_64-pc-windows-gnullvm/release/pharen.exe target/x86_64-pc-windows-gnullvm/release/WebView2Loader.dll "$MINGW_ROOT/x86_64-w64-mingw32/bin/libunwind.dll" bundles/windows/
NSISDIR="$NSIS_ROOT/share/nsis" "$NSIS_ROOT/bin/makensis" -V2 packaging/windows.nsi
