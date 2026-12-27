#!/bin/bash
# Builds the program that writes subtitles (whisper.cpp) into vendor/hear, where the app and its installers look for it.
# tools/hear.sh linux | windows     Needs: git cmake g++ glslc libvulkan-dev spirv-headers, and mingw-w64 for Windows
set -e
cd "$(dirname "$0")/.."; root=$PWD
case $1 in linux|windows) t=$1;; *) echo "linux or windows"; exit 1;; esac
src=${HEAR_SRC:-$root/vendor/src}; mkdir -p "$src"
get() { [ -d "$src/$1" ] || git clone -q --depth 1 --branch "$3" "$2" "$src/$1"; }
get whisper.cpp https://github.com/ggml-org/whisper.cpp v1.9.6
b=${HEAR_BUILD:-$root/vendor/build/hear-$t}; o=$root/vendor/hear/$t; mkdir -p "$b" "$o"
set -- -S "$src/whisper.cpp" -B "$b" -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=ON -DGGML_BACKEND_DL=ON -DGGML_NATIVE=OFF -DGGML_CPU_ALL_VARIANTS=ON -DGGML_VULKAN=ON -DGGML_OPENMP=OFF -DWHISPER_BUILD_TESTS=OFF -DWHISPER_BUILD_SERVER=OFF
if [ $t = windows ]; then
    get Vulkan-Headers https://github.com/KhronosGroup/Vulkan-Headers v1.4.328
    { echo "LIBRARY vulkan-1.dll"; echo EXPORTS; grep -oP 'VKAPI_CALL \Kvk\w+(?=\()' "$src/Vulkan-Headers/include/vulkan/vulkan_core.h" | grep -Pv '[A-Z]{2,}$' | sort -u; } > "$b/vulkan-1.def"
    x86_64-w64-mingw32-dlltool -d "$b/vulkan-1.def" -l "$b/libvulkan-1.a"
    # What older mingw headers lack.
    cat > "$b/lack.h" <<'H'
#ifdef __cplusplus
extern "C++" {
#endif
#include <windows.h>
#ifdef __cplusplus
}
#endif
#if !defined(THREAD_POWER_THROTTLING_CURRENT_VERSION)
#define THREAD_POWER_THROTTLING_CURRENT_VERSION 1
#define THREAD_POWER_THROTTLING_EXECUTION_SPEED 1
typedef struct _THREAD_POWER_THROTTLING_STATE { ULONG Version, ControlMask, StateMask; } THREAD_POWER_THROTTLING_STATE;
#endif
H
    mkdir -p "$b/inc"; cp -r /usr/include/spirv "$b/inc/"
    s="-static-libgcc -static-libstdc++ -Wl,--exclude-libs,libgcc.a:libgcc_eh.a:libstdc++.a:libsupc++.a:libwinpthread.a -Wl,-Bstatic,--whole-archive -lwinpthread -Wl,--no-whole-archive"
    set -- "$@" -DCMAKE_SYSTEM_NAME=Windows -DCMAKE_SYSTEM_PROCESSOR=x86_64 -DCMAKE_C_COMPILER=x86_64-w64-mingw32-gcc-posix -DCMAKE_CXX_COMPILER=x86_64-w64-mingw32-g++-posix \
        "-DCMAKE_CXX_FLAGS=-D_WIN32_WINNT=0x0A00 -Wa,-mbig-obj -I$b/inc" "-DCMAKE_C_FLAGS=-D_WIN32_WINNT=0x0A00 -include $b/lack.h" "-DCMAKE_SHARED_LINKER_FLAGS=$s" "-DCMAKE_MODULE_LINKER_FLAGS=$s" "-DCMAKE_EXE_LINKER_FLAGS=$s" \
        -DVulkan_INCLUDE_DIR="$src/Vulkan-Headers/include" -DVulkan_LIBRARY="$b/libvulkan-1.a" -DVulkan_GLSLC_EXECUTABLE="$(command -v glslc)"
fi
cmake "$@" > "$b/cmake.log" 2>&1 || { tail -30 "$b/cmake.log"; exit 1; }
cmake --build "$b" -j"${JOBS:-$(nproc)}" --target whisper-cli ggml-vulkan $(cd "$src/whisper.cpp" && grep -oP 'ggml_add_cpu_backend_variant\(\K\w+' ggml/src/CMakeLists.txt | sort -u | sed 's/^/ggml-cpu-/' | while read v; do cmake --build "$b" --target help | grep -qw "$v" && echo "$v"; done)
rm -f "$o"/*
if [ $t = linux ]; then
    cp "$b/bin/whisper-cli" "$o/outtake-hear"
    for l in "$b"/bin/lib*.so "$b"/src/lib*.so "$b"/ggml/src/lib*.so; do [ -e "$l" ] || continue; n=$(objdump -p "$l" | awk '/SONAME/{print $2}'); cp -L "$l" "$o/${n:-$(basename "$l")}"; done
    strip --strip-unneeded "$o"/*; chmod +x "$o/outtake-hear"
    patchelf --set-rpath '$ORIGIN' "$o"/* 2>/dev/null || true
else
    cp "$b/bin/whisper-cli.exe" "$o/outtake-hear.exe"; cp "$b"/bin/*.dll "$o/"
    x86_64-w64-mingw32-strip "$o"/*
fi
cp "$src/whisper.cpp/LICENSE" "$o/LICENSE.txt"; du -sh "$o"
