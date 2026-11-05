#!/bin/zsh
# usage: build-stack.sh host|arm64-v8a|armeabi-v7a|x86_64
# The Mac (host) and Android arm64-v8a and armeabi-v7a paths have run. x86_64 has not: the Mac emulator runs arm64-v8a.
# Builds LGPL FFmpeg (shared), then libass and libplacebo (static), then libmpv (shared, -Dgpl=false).
# Android targets need NDK=<path to NDK>. Output: build/<target>/prefix
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD; T=$1; B=$ROOT/build/$T; P=$B/prefix; API=${API:-28}
mkdir -p $B $P results/$T
MESON=(/usr/bin/python3 -I $ROOT/src/meson/meson.py)
TOOLS=$ROOT/build/tools

# pkg-config is not installed on this Mac, so build pkgconf for the host once.
if [[ ! -x $TOOLS/bin/pkg-config ]]; then
  ${MESON[@]} setup $ROOT/build/pkgconf-b $ROOT/src/pkgconf --prefix=$TOOLS --default-library=static >/dev/null
  ninja -C $ROOT/build/pkgconf-b install >/dev/null
  ln -sf pkgconf $TOOLS/bin/pkg-config
fi
export PATH=$TOOLS/bin:$PATH PKG_CONFIG_LIBDIR=$P/lib/pkgconfig PKG_CONFIG_PATH=$P/lib/pkgconfig

CROSS=(); FF_CROSS=(); LD16=()
case $T in
  host) HOSTOPTS=(-Dcoreaudio=disabled -Dcocoa=disabled -Davfoundation=disabled -Dswift-build=disabled -Dmacos-media-player=disabled -Dvideotoolbox-gl=disabled -Dvideotoolbox-pl=disabled -Dgl=disabled) ;;
  *)
    : ${NDK:?set NDK}
    TC=$NDK/toolchains/llvm/prebuilt/darwin-x86_64
    case $T in
      arm64-v8a)   TR=aarch64-linux-android; CL=aarch64-linux-android$API; ARCH=aarch64; CPU=armv8a; MC=aarch64; ;;
      armeabi-v7a) TR=arm-linux-androideabi; CL=armv7a-linux-androideabi$API; ARCH=arm; CPU=armv7-a; MC=arm; ;;
      x86_64)      TR=x86_64-linux-android; CL=x86_64-linux-android$API; ARCH=x86_64; CPU=x86-64; MC=x86_64; ;;
    esac
    LD16=(-Wl,-z,max-page-size=16384 -Wl,-z,common-page-size=16384)
    cat > $B/cross.txt <<CF
[binaries]
c = '$TC/bin/$CL-clang'
cpp = '$TC/bin/$CL-clang++'
ar = '$TC/bin/llvm-ar'
strip = '$TC/bin/llvm-strip'
pkg-config = '$TOOLS/bin/pkg-config'
[built-in options]
c_link_args = ['-Wl,-z,max-page-size=16384','-Wl,-z,common-page-size=16384','-Wl,--exclude-libs,ALL','-lc++_static','-lc++abi']
cpp_link_args = ['-Wl,-z,max-page-size=16384','-Wl,-z,common-page-size=16384','-Wl,--exclude-libs,ALL','-static-libstdc++']
[host_machine]
system = 'android'
cpu_family = '$MC'
cpu = '$MC'
endian = 'little'
CF
    CROSS=(--cross-file $B/cross.txt)
    FF_CROSS=(--enable-cross-compile --target-os=android --arch=$ARCH --cpu=$CPU --sysroot=$TC/sysroot
      --cc=$TC/bin/$CL-clang --cxx=$TC/bin/$CL-clang++ --ar=$TC/bin/llvm-ar --nm=$TC/bin/llvm-nm
      --ranlib=$TC/bin/llvm-ranlib --strip=$TC/bin/llvm-strip --pkg-config=$TOOLS/bin/pkg-config
      --enable-jni --enable-mediacodec --disable-vulkan)
    [[ $T == x86_64 ]] && FF_CROSS+=(--disable-x86asm)   # no nasm on this Mac; x86_64 is emulator-only
    HOSTOPTS=(-Degl-android=enabled -Dgl=enabled -Dandroid-media-ndk=enabled -Daudiotrack=enabled -Dopensles=enabled)
    ;;
esac

# ---- FFmpeg: no --enable-gpl, no --enable-nonfree, no external libraries
if [[ ! -f $P/lib/pkgconfig/libavcodec.pc ]]; then
  mkdir -p $B/ffmpeg && cd $B/ffmpeg
  LDX=(); [[ $T != host ]] && LDX=(--extra-ldflags="${LD16[*]}")
  $ROOT/src/ffmpeg/configure --prefix=$P --enable-shared --disable-static --disable-programs --disable-doc \
    --disable-debug --disable-autodetect --disable-network --disable-avdevice --disable-encoders --disable-muxers --enable-zlib \
    --enable-pic ${FF_CROSS[@]} ${LDX[@]} > $ROOT/results/$T/ffmpeg-configure.txt 2>&1
  grep -E '^License:|^licen' $ROOT/results/$T/ffmpeg-configure.txt || true
  make -j8 > $B/ffmpeg-make.log 2>&1
  make install > /dev/null 2>&1
  cd $ROOT
fi

msetup() { # name srcdir options...
  local n=$1 s=$2; shift 2
  [[ -f $B/$n/build.ninja ]] || ${MESON[@]} setup $B/$n $s --prefix=$P --libdir=lib --buildtype=release --strip \
     --default-library=static --pkg-config-path=$P/lib/pkgconfig --wrap-mode=nodownload ${CROSS[@]} "$@" > $B/$n-setup.log 2>&1
  ninja -C $B/$n install > $B/$n-build.log 2>&1
}
msetup freetype $ROOT/src/freetype -Dzlib=disabled -Dbzip2=disabled -Dpng=disabled -Dbrotli=disabled -Dharfbuzz=disabled -Dtests=disabled
msetup fribidi  $ROOT/src/fribidi -Ddocs=false -Dbin=false -Dtests=false
msetup harfbuzz $ROOT/src/harfbuzz -Dfreetype=enabled -Dglib=disabled -Dgobject=disabled -Dcairo=disabled -Dicu=disabled -Dtests=disabled -Dintrospection=disabled -Ddocs=disabled -Dutilities=disabled -Dcoretext=disabled -Dbenchmark=disabled
msetup libass   $ROOT/src/libass -Dfontconfig=disabled -Ddirectwrite=disabled -Dcoretext=disabled -Drequire-system-font-provider=false -Dlibunibreak=disabled
msetup libplacebo $ROOT/src/libplacebo -Dvulkan=disabled -Dopengl=disabled -Dd3d11=disabled -Dglslang=disabled -Dshaderc=disabled -Dlcms=disabled -Ddovi=disabled -Dlibdovi=disabled -Ddemos=false -Dunwind=disabled -Dxxhash=disabled

# ---- libmpv: LGPL only
msetup mpv $ROOT/src/mpv --default-library=shared -Dgpl=false -Dlibmpv=true -Dcplayer=false -Dbuild-date=false \
  -Dlua=disabled -Djavascript=disabled -Dmanpage-build=disabled -Dhtml-build=disabled -Dlibarchive=disabled \
  -Dlibavdevice=disabled -Duchardet=disabled -Dvulkan=disabled -Diconv=disabled ${HOSTOPTS[@]}

# Android only: the link allows undefined names, and the failure shows only at load time. Static libplacebo needs C++ code.
if [[ $T != host ]]; then
  U=$($TC/bin/llvm-nm -D --undefined-only $P/lib/libmpv.so | awk '{print $NF}' | grep -E '^_Z|^__cxa_(throw|begin)' || true)
  if [[ -n $U ]]; then echo "libmpv has unresolved C++ names:"; echo $U | head; exit 1; fi
fi

# Evidence
grep -nE 'gpl|License|Run-time|libplacebo|Build|licen' $B/mpv-setup.log | head -20 > results/$T/mpv-setup-licence.txt || true
${MESON[@]} introspect $B/mpv --buildoptions 2>/dev/null | /usr/bin/python3 -I -c 'import json,sys;[print(o["name"],o["value"]) for o in json.load(sys.stdin) if o["name"] in("gpl","libmpv","cplayer")]' > results/$T/mpv-options.txt
{ grep -E '^License:' results/$T/ffmpeg-configure.txt; grep -E 'CONFIG_(GPL|NONFREE|VERSION3) ' $B/ffmpeg/config.h; grep -E 'HAVE_GPL ' $B/mpv/config.h; cat results/$T/mpv-options.txt; } > results/$T/licence-flags.txt
setopt null_glob; du -sh $P/lib/*.so* $P/lib/*.dylib | tee results/$T/libs.txt
