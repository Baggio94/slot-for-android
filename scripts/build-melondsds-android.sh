#!/usr/bin/env bash
# Reproducible arm64 build of melonDS DS, the libretro Nintendo DS core
# (JesseTG/melonds-ds 1.4.0, 2026-09-27), from a pinned upstream commit and
# its own CMake project. Its dependencies come from CMake FetchContent; the
# melonDS fork it builds on, which upstream names by branch, is pinned here
# to the commit that branch held at the release.
# Software renderer only (slot. gives cores no GL context), the ARM64 JIT on,
# only the libretro API exported. No BIOS, firmware or ROMs: without them the core
# boots decrypted DS games on melonDS's built-in FreeBIOS and firmware.
# Requires git, cmake 3.19+ and Android NDK 27+.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
NDK="${ANDROID_NDK_HOME:-${ANDROID_SDK_ROOT:?Set ANDROID_NDK_HOME or ANDROID_SDK_ROOT}/ndk/27.2.12479018}"
[ -f "$NDK/build/cmake/android.toolchain.cmake" ] || { echo "Android NDK not found in $NDK" >&2; exit 1; }
case "$(uname -s)" in
  Darwin) NDK_HOST="darwin-x86_64" ;;
  Linux) NDK_HOST="linux-x86_64" ;;
  *) echo "Unsupported build host: $(uname -s)" >&2; exit 1 ;;
esac
LLVM="$NDK/toolchains/llvm/prebuilt/$NDK_HOST/bin"
# melonDS DS v1.4.0, and JesseTG/melonDS jtg/fix-uninitialized-opengl as it
# stood at that release (2026-09-15).
PIN=f394adbacb5722ee97c1b37c8064da9a25818310
MELONDS_PIN=16f127dbb587a73371827ce79689c5d237c4b59b
OUT="$ROOT/.build/melondsds"
SRC="$OUT/source"
BUILD="$OUT/android-arm64"
mkdir -p "$OUT"
if [ ! -d "$SRC/.git" ]; then
  git init -q "$SRC"
  git -C "$SRC" remote add origin https://github.com/JesseTG/melonds-ds.git
fi
# Start from a clean tree: the last build's patches would block a checkout.
if git -C "$SRC" rev-parse -q --verify HEAD >/dev/null; then
  git -C "$SRC" checkout -q -- .
fi
if [ "$(git -C "$SRC" rev-parse HEAD 2>/dev/null || true)" != "$PIN" ]; then
  git -C "$SRC" fetch --depth=1 origin "$PIN"
  git -C "$SRC" checkout --detach -q FETCH_HEAD
fi
# Patches for this core, applied strictly: never a half-patched source.
PATCHES=()
for patch_file in "$ROOT/cores/melondsds"/*.patch; do
  [ -e "$patch_file" ] || continue
  patch="$(basename "$patch_file")"
  if git -C "$SRC" apply --reverse --check "$patch_file" >/dev/null 2>&1; then
    echo "Already applied: $patch"
  elif git -C "$SRC" apply --check "$patch_file"; then
    git -C "$SRC" apply "$patch_file"
    echo "Applied: $patch"
  else
    echo "Patch mismatch (refusing to use unsafe melonDS DS source): $patch" >&2
    exit 1
  fi
  PATCHES+=("\"$patch\"")
done
# ENABLE_OPENGL is already off on Android upstream; said here so it stays so.
# Networking keeps upstream's defaults: melonDS DS 1.4.0 builds its network
# glue (net/net.cpp, the core's NetState) whatever the options say, so
# ENABLE_NETWORKING=OFF, or ENABLE_DYNAMIC=OFF to leave out libpcap direct
# mode, fails to compile. The melonds_network_mode option picks the bridge
# (disabled, indirect = user-mode slirp, the default, or direct = libpcap,
# which Android doesn't have).
# The core is a CMake MODULE and upstream exports every symbol in it
# (melonDS, zlib, libretro-common with its own retro_vfs_*): a version script
# keeps all but the libretro API inside, so none of it binds to another core
# in slot.'s process.
API="retro_api_version retro_cheat_reset retro_cheat_set retro_deinit
  retro_get_memory_data retro_get_memory_size retro_get_region
  retro_get_system_av_info retro_get_system_info retro_init retro_load_game
  retro_load_game_special retro_reset retro_run retro_serialize
  retro_serialize_size retro_set_audio_sample retro_set_audio_sample_batch
  retro_set_controller_port_device retro_set_environment retro_set_input_poll
  retro_set_input_state retro_set_video_refresh retro_unload_game
  retro_unserialize"
{ echo "{ global:"; printf '  %s;\n' $API; echo "  local: *; };"; } > "$OUT/exports.map"
LDFLAGS="-Wl,-z,max-page-size=16384 -Wl,--version-script=$OUT/exports.map"
cmake -S "$SRC" -B "$BUILD" -G Ninja \
  -DCMAKE_TOOLCHAIN_FILE="$NDK/build/cmake/android.toolchain.cmake" \
  -DANDROID_ABI=arm64-v8a -DANDROID_PLATFORM=android-31 \
  -DANDROID_STL=c++_static \
  -DANDROID_SUPPORT_FLEXIBLE_PAGE_SIZES=ON \
  -DCMAKE_SHARED_LINKER_FLAGS="$LDFLAGS" -DCMAKE_MODULE_LINKER_FLAGS="$LDFLAGS" \
  -DCMAKE_BUILD_TYPE=Release \
  -DMELONDS_REPOSITORY_TAG="$MELONDS_PIN" \
  -DENABLE_OPENGL=OFF -DENABLE_JIT=ON \
  -DENABLE_THREADED_RENDERER=ON \
  -DBUILD_TESTING=OFF -DTRACY_ENABLE=OFF
LIB="$BUILD/src/libretro/melondsds_libretro_android.so"
# Always relink: ninja can't see a change in the version script.
rm -f "$LIB"
cmake --build "$BUILD" --target melondsds_libretro -j "$(nproc 2>/dev/null || sysctl -n hw.ncpu)"
[ -s "$LIB" ] || { echo "melonDS DS libretro core missing" >&2; exit 1; }
# The JIT must be in: the interpreter alone is too slow for a phone SoC.
grep -q -- '-DJIT_ENABLED' "$BUILD/build.ninja" || { echo "melonDS DS built without its JIT" >&2; exit 1; }
SYMBOLS="$("$LLVM/llvm-nm" -D --defined-only "$LIB")"
for symbol in retro_init retro_load_game retro_run retro_serialize retro_unserialize \
  retro_get_system_av_info; do
  grep -q " $symbol$" <<< "$SYMBOLS" || {
    echo "Missing libretro symbol in melonDS DS: $symbol" >&2
    exit 1
  }
done
if [ "$(awk '$2 ~ /^[TDBRVW]$/ { print $3 }' <<< "$SYMBOLS" | sort)" != "$(printf '%s\n' $API | sort)" ]; then
  echo "melonDS DS exports other than the libretro API" >&2
  exit 1
fi
if "$LLVM/llvm-readelf" -d "$LIB" | grep -F 'libc++_shared.so'; then
  echo "melonDS DS must link libc++ statically" >&2
  exit 1
fi
if "$LLVM/llvm-readelf" -lW "$LIB" | awk '$1 == "LOAD" && $NF != "0x4000" { bad = 1 } END { exit !bad }'; then
  echo "melonDS DS is not aligned for 16 KiB pages" >&2
  exit 1
fi
DEST="$ROOT/android/app/src/main/jniLibs/arm64-v8a"
LICENCES="$ROOT/android/app/src/main/assets/licenses"
mkdir -p "$DEST" "$LICENCES"
"$LLVM/llvm-strip" --strip-unneeded -o "$DEST/libmelondsds_libretro.so" "$LIB"
# GPL 3.0, with the licences of melonDS, FreeBIOS and everything else
# built in, as the core gathers them.
cp "$BUILD/melondsds-LICENSE.txt" "$LICENCES/melondsds-LICENSE.txt"
PATCH_LIST="$(IFS=,; echo "${PATCHES[*]:-}")"
cat > "$ROOT/android/app/src/main/assets/core-build-melondsds.json" <<JSON
{"core":"melondsds","revision":"$PIN","melonds":"$MELONDS_PIN","patches":[$PATCH_LIST]}
JSON
echo "melonDS DS arm64 core: $DEST/libmelondsds_libretro.so"
