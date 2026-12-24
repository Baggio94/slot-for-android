#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
NDK="${ANDROID_NDK_HOME:-${ANDROID_SDK_ROOT:?Set ANDROID_NDK_HOME or ANDROID_SDK_ROOT}/ndk/27.2.12479018}"
PIN=6e87946d10732cd6d56b6399bdf4d53029086b42
HEADER=0dba3604873f41c37cd166dfb700a335743cc343
OUT="$ROOT/.build/dsperate"
SRC="$OUT/source"
BUILD="$OUT/arm64"
mkdir -p "$OUT"
if [ ! -d "$SRC/.git" ]; then
  git init -q "$SRC"
  git -C "$SRC" remote add origin https://github.com/beebono/DSperate.git
fi
if [ "$(git -C "$SRC" rev-parse HEAD 2>/dev/null || true)" != "$PIN" ]; then
  git -C "$SRC" fetch --depth=1 origin "$PIN"
  git -C "$SRC" checkout -q --detach FETCH_HEAD
fi
PATCH="$ROOT/cores/dsperate/clang.patch"
if ! git -C "$SRC" apply --reverse --check "$PATCH" 2>/dev/null; then
  git -C "$SRC" apply "$PATCH"
fi
curl -fsSL --retry 3 "https://raw.githubusercontent.com/libretro/libretro-common/$HEADER/include/libretro.h" -o "$OUT/libretro.h"
cmake -S "$ROOT/cores/dsperate" -B "$BUILD" -DUPSTREAM="$SRC" -DHEADERS="$OUT" \
  -DCMAKE_TOOLCHAIN_FILE="$NDK/build/cmake/android.toolchain.cmake" \
  -DANDROID_SUPPORT_FLEXIBLE_PAGE_SIZES=ON -DANDROID_ABI=arm64-v8a -DANDROID_PLATFORM=android-31 -DANDROID_STL=c++_static -DCMAKE_BUILD_TYPE=Release
cmake --build "$BUILD" --target dsperate_libretro -j 4
APP="$ROOT/android/app/src/main"
mkdir -p "$APP/jniLibs/arm64-v8a" "$APP/assets/licenses"
"$NDK"/toolchains/llvm/prebuilt/*/bin/llvm-strip --strip-unneeded -o "$APP/jniLibs/arm64-v8a/libdsperate_libretro.so" "$BUILD/libdsperate_libretro.so"
cp "$SRC/LICENSE" "$APP/assets/licenses/dsperate-LICENSE.txt"
echo "{\"core\":\"dsperate\",\"revision\":\"$PIN\",\"libretro_header\":\"$HEADER\"}" > "$APP/assets/core-build-dsperate.json"
