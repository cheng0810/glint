#!/bin/sh
# Builds the HEIC decoder that is linked into Glint for Linux. build.rs runs it.
# Usage: native/heif/build-linux.sh FOLDER, which receives lib/lib{photoviewer_heif,heif,de265}.a
set -eu
here=$(cd "$(dirname "$0")" && pwd)
archives=$here/../../assets/codecs/heif/source
mkdir -p "$1"
out=$(cd "$1" && pwd)
heif=libheif-1.23.7
de265=libde265-1.1.3
finished=$out/finished
compiler=${CXX:-c++}
if [ "$(cat "$finished" 2> /dev/null)" = "$compiler" ] && [ -z "$(find "$0" "$here/bridge.cpp" "$archives/$heif.tar.gz" "$archives/$de265.tar.gz" -newer "$finished")" ]; then
    exit 0
fi
rm -rf "$finished" "$out/source" "$out/build" "$out/include" "$out/lib"
mkdir -p "$out/source" "$out/build/bridge"
for name in "$heif" "$de265"; do tar -xzf "$archives/$name.tar.gz" -C "$out/source"; done
# No folder of the computer that builds Glint may end up in it.
hidden_folder=-ffile-prefix-map=$out=.
flags="-fPIC -fvisibility=hidden -ffunction-sections -fdata-sections"
build() {
    name=$1
    shift
    cmake -S "$out/source/$name" -B "$out/build/$name" -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF \
        -DCMAKE_POSITION_INDEPENDENT_CODE=ON "-DCMAKE_C_FLAGS=$flags \"$hidden_folder\"" "-DCMAKE_CXX_FLAGS=$flags \"$hidden_folder\"" \
        "-DCMAKE_INSTALL_PREFIX=$out" -DCMAKE_INSTALL_LIBDIR=lib "$@"
    cmake --build "$out/build/$name" --parallel "${NUM_JOBS:-4}"
    cmake --install "$out/build/$name"
}
build "$de265" -DENABLE_DECODER=OFF -DENABLE_ENCODER=OFF -DENABLE_SDL=OFF -DENABLE_AVX512=OFF
# Every codec but libde265 stays out, whatever is installed on this computer.
disabled=$(sed -n 's/^plugin_option(\([A-Za-z0-9_]*\).*/\1/p' "$out/source/$heif/CMakeLists.txt" | grep -vx LIBDE265 | sed 's/.*/-DWITH_&=OFF/')
# shellcheck disable=SC2086 # One word for each codec.
build "$heif" $disabled -DWITH_LIBDE265=ON "-DLIBDE265_INCLUDE_DIR=$out/include" "-DLIBDE265_LIBRARY=$out/lib/libde265.a" \
    -DENABLE_PLUGIN_LOADING=OFF -DWITH_LIBSHARPYUV=OFF -DWITH_EXAMPLES=OFF -DWITH_GDK_PIXBUF=OFF \
    -DBUILD_TESTING=OFF -DBUILD_DOCUMENTATION=OFF
# shellcheck disable=SC2086
"$compiler" -std=c++17 -O2 $flags "$hidden_folder" -DLIBHEIF_STATIC_BUILD "-I$out/include" -c "$here/bridge.cpp" -o "$out/build/bridge/bridge.o"
ar rcs "$out/lib/libphotoviewer_heif.a" "$out/build/bridge/bridge.o"
# Glint can close while a thread still decodes, so nothing of the decoder may be destroyed then.
for name in photoviewer_heif heif de265; do
    objcopy --redefine-sym __cxa_atexit=photoviewer_heif_keep "$out/lib/lib$name.a"
done
rm -rf "$out/source" "$out/build"
echo "$compiler" > "$finished"
