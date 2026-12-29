#!/bin/bash
# Gets FFmpeg's libraries into vendor/ffmpeg, where the app's build looks for them.
# tools/ffmpeg.sh            takes them from an installed Outtake (Linux only, a moment)
# tools/ffmpeg.sh linux      builds them from their sources (10 to 20 minutes)
# tools/ffmpeg.sh windows    the same for Windows, from Linux with mingw-w64
# Building needs: git gcc g++ make nasm meson ninja-build pkg-config zlib1g-dev, and mingw-w64 for Windows
set -e
cd "$(dirname "$0")/.."; root=$PWD
if [ -z "$1" ]; then
    from="$HOME/.local/lib/outtake/lib"; to=$root/vendor/ffmpeg/linux/lib
    [ -d "$from" ] || { echo "Outtake isn't installed here. Install it first, or run: tools/ffmpeg.sh linux"; exit 1; }
    mkdir -p "$to"; cp "$from"/lib*.so.* "$to/"
    for l in "$to"/lib*.so.*; do ln -sf "$(basename "$l")" "$to/$(basename "$l" | sed 's/\.so\..*/.so/')"; done
    # The program that writes subtitles comes along.
    [ -d "$from/hear" ] && { mkdir -p "$root/vendor/hear/linux"; cp "$from/hear"/* "$root/vendor/hear/linux/"; }
    echo "FFmpeg's libraries are in vendor/ffmpeg/linux"; exit 0
fi
case $1 in linux) T=linux;; windows) T=win;; *) echo "linux or windows"; exit 1;; esac
S=$root/vendor/src; mkdir -p "$S"
get() { [ -d "$S/$1" ] || git clone -q --depth 1 --branch "$3" "$2" "$S/$1"; }
get ffmpeg https://github.com/FFmpeg/FFmpeg n8.1.4
get openh264 https://github.com/cisco/openh264 v2.6.0
get dav1d https://github.com/videolan/dav1d 1.5.3
get libvpx https://github.com/webmproject/libvpx v1.15.2
get nv-codec-headers https://github.com/FFmpeg/nv-codec-headers n11.1.5.4
get AMF https://github.com/GPUOpen-LibrariesAndSDKs/AMF v1.5.3
get Vulkan-Headers https://github.com/KhronosGroup/Vulkan-Headers v1.4.328
B=$root/vendor/build/ffmpeg-$T; P=$B/prefix; mkdir -p "$B" "$P"
export PKG_CONFIG_PATH=$P/lib/pkgconfig PKG_CONFIG_LIBDIR=$P/lib/pkgconfig
if [ $T = win ]; then X="--host=x86_64-w64-mingw32"; CP=x86_64-w64-mingw32-; fi
make -s -C $S/nv-codec-headers PREFIX=$P install
cp -r $S/Vulkan-Headers/include/* $P/include/
mkdir -p $P/include/AMF && cp -r $S/AMF/amf/public/include/* $P/include/AMF/
# OpenH264 (BSD-2): software fallback where no graphics card can encode
rm -rf $B/oh && cp -r $S/openh264 $B/oh
if [ $T = win ]; then make -s -C $B/oh OS=mingw_nt ARCH=x86_64 CC=${CP}gcc CXX=${CP}g++ AR=${CP}ar PREFIX=$P -j3 install-static
else make -s -C $B/oh ARCH=x86_64 PREFIX=$P -j3 install-static; fi
# dav1d (BSD-2)
if [ $T = win ]; then cat > $B/cross.txt <<C
[binaries]
c = '${CP}gcc'
cpp = '${CP}g++'
ar = '${CP}ar'
strip = '${CP}strip'
[host_machine]
system = 'windows'
cpu_family = 'x86_64'
cpu = 'x86_64'
endian = 'little'
C
CR="--cross-file $B/cross.txt"; fi
rm -rf $B/dav1d; meson setup $B/dav1d $S/dav1d $CR --prefix=$P --libdir=lib --default-library=static -Denable_tools=false -Denable_tests=false --buildtype=release >/dev/null
ninja -C $B/dav1d install >/dev/null
# libvpx (BSD-3): see-through films in WebM, and writing them
rm -rf $B/vpx; mkdir -p $B/vpx; ( cd $B/vpx; if [ $T = win ]; then export CROSS=$CP; V="--target=x86_64-win64-gcc"; else V="--target=x86_64-linux-gcc"; fi
$S/libvpx/configure $V --prefix=$P --disable-examples --disable-tools --disable-docs --disable-unit-tests --enable-pic --disable-shared --enable-static --enable-runtime-cpu-detect --enable-vp9-highbitdepth >/dev/null && make -s -j4 >/dev/null 2>&1 && make -s install >/dev/null )
rm -rf $B/ff; mkdir -p $B/ff && cd $B/ff
O="--prefix=$P --enable-shared --disable-static --disable-programs --disable-doc --disable-debug --disable-network --disable-autodetect --disable-avdevice
 --enable-libdav1d --enable-libvpx --enable-libopenh264 --enable-ffnvcodec --enable-nvenc --enable-nvdec --enable-cuvid --enable-cuda --enable-amf --enable-zlib
 --disable-encoders --enable-encoder=libvpx_vp9,h264_nvenc,hevc_nvenc,av1_nvenc,h264_amf,hevc_amf,av1_amf,libopenh264,h264_mf,hevc_mf,h264_vulkan,hevc_vulkan,av1_vulkan,aac,pcm_s16le,pcm_s24le,pcm_f32le,flac,png,apng,gif,mjpeg,rawvideo,prores_ks,qtrle,wrapped_avframe
 --disable-muxers --enable-muxer=matroska,webm,mp4,mov,ipod,gif,apng,wav,image2,flac,null,segment,adts
 --disable-protocols --enable-protocol=file,pipe,data
 --disable-filters --enable-filter=scale,format,palettegen,paletteuse,split,fps,yadif,bwdif,null,anull,aresample,atempo,loudnorm,ebur128,showwavespic,testsrc2,sine,aformat,buffer,buffersink,abuffer,abuffersink,color,colorspace
 --disable-hwaccel=*_vaapi --pkg-config=pkg-config --pkg-config-flags=--static"
if [ $T = win ]; then O="$O --arch=x86_64 --target-os=mingw32 --cross-prefix=$CP --enable-mediafoundation --enable-d3d11va --enable-dxva2 --extra-ldflags=-static --extra-libs=-lstdc++"
else O="$O --enable-vulkan --extra-libs=-lstdc++ --extra-cflags=-I$P/include --extra-ldsoflags=-Wl,-rpath,'\$\$ORIGIN'"; fi
$S/ffmpeg/configure $O > conf.log 2>&1 || { tail -30 conf.log; tail -30 ffbuild/config.log; exit 1; }
make -s -j4 > make.log 2>&1 || { grep -n error make.log | head; tail -5 make.log; exit 1; }
make -s install >/dev/null
du -sh $P/lib || true; echo DONE $T
cd "$root"
if [ $T = win ]; then to=vendor/ffmpeg/windows; mkdir -p $to/bin $to/lib; cp $P/bin/*.dll $to/bin/; cp $P/lib/lib{avcodec,avfilter,avformat,avutil,swresample,swscale}.dll.a $to/lib/; x86_64-w64-mingw32-strip $to/bin/*.dll
else to=vendor/ffmpeg/linux; mkdir -p $to/lib; cp -a $P/lib/lib{avcodec,avfilter,avformat,avutil,swresample,swscale}.so* $to/lib/; strip --strip-unneeded $to/lib/*.so; fi
echo "FFmpeg's libraries are in $to"
