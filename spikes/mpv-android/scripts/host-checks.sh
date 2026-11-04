#!/bin/zsh
# Mac-only stand-ins: LGPL report, Media3 JNI wrapper against this FFmpeg, both libraries in one process.
set -uo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD; P=$ROOT/build/host/prefix; O=$ROOT/build/host; R=$ROOT/results/host; JDK=$ROOT/src/jdk/Contents/Home
D=$ROOT/src/media3/libraries/decoder_ffmpeg/src/main/jni
clang -O1 -I$P/include $ROOT/harness/licences.c -L$P/lib -lavcodec -lavfilter -lavformat -lavutil -lswresample -lswscale -lmpv -Wl,-rpath,$P/lib -o $O/licences 2>/dev/null
$O/licences > $R/licences.txt 2>&1
clang++ -std=c++11 -shared -fvisibility=hidden -O2 -I$ROOT/harness/stub -I$JDK/include -I$JDK/include/darwin -I$P/include $D/ffmpeg_jni.cc \
  -L$P/lib -lswresample -lavcodec -lavutil -Wl,-rpath,$P/lib -o $O/libffmpegJNI.dylib > $O/jni.log 2>&1; echo "jni compile rc=$?, $(grep -c "error:" $O/jni.log) lines with error (xcrun cache noise only if 1), $(grep -c "warning:" $O/jni.log) warnings" | tee $R/jni-compile.txt; grep -E "error:" $O/jni.log | grep -v xcrun_db >> $R/jni-compile.txt
clang -O1 -I$P/include $ROOT/harness/sharetest.c -o $O/sharetest 2>/dev/null
$O/sharetest $O/libffmpegJNI.dylib $P/lib/libmpv.dylib 2>&1 | grep -v libswift | sed "s#$ROOT/##" > $R/one-process.txt
otool -L $O/libffmpegJNI.dylib $P/lib/libmpv.dylib | grep -E "libav|libsw|:$" | sed "s#$ROOT/##" >> $R/one-process.txt
mkdir -p $O/classes
$JDK/bin/javac -d $O/classes $ROOT/harness/java/androidx/media3/decoder/*.java $ROOT/harness/java/androidx/media3/decoder/ffmpeg/*.java
$JDK/bin/java -cp $O/classes androidx.media3.decoder.ffmpeg.FfmpegLibrary $P/lib/libmpv.dylib $O/libffmpegJNI.dylib 2>&1 | sed "s#$ROOT/##" > $R/jni-jvm.txt
# Exported symbol overlap between the three kinds of library
nm -gU $O/libffmpegJNI.dylib | awk '{print $3}' | sort -u > $O/s-jni
nm -gU $P/lib/libmpv.dylib | awk '{print $3}' | sort -u > $O/s-mpv
for l in avcodec avutil avformat avfilter swscale swresample; do nm -gU $P/lib/lib$l.dylib | awk '{print $3}'; done | sort -u > $O/s-ff
{ echo "exports: jni=$(wc -l < $O/s-jni) mpv=$(wc -l < $O/s-mpv) ffmpeg=$(wc -l < $O/s-ff)"
  echo "jni & ffmpeg: $(comm -12 $O/s-jni $O/s-ff | wc -l)"; echo "mpv & ffmpeg: $(comm -12 $O/s-mpv $O/s-ff | wc -l)"; echo "jni & mpv: $(comm -12 $O/s-jni $O/s-mpv | wc -l)"; } > $R/symbols.txt
# Does libmpv carry a private copy of FFmpeg code? (static libass etc. are expected, libav* is not)
nm -U $P/lib/libmpv.dylib 2>/dev/null | grep -cE ' (T|t) _(avcodec_send_packet|av_malloc|avformat_open_input)$' >> $R/symbols.txt
cat $R/licences.txt $R/one-process.txt $R/jni-jvm.txt $R/symbols.txt | grep -v libswift | cut -c1-200
