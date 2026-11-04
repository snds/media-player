package androidx.media3.decoder.ffmpeg;
/* Host smoke test only: same class name so the JNI symbol names match. Written for this spike. */
public final class FfmpegLibrary {
  static native String ffmpegGetVersion();
  static native int ffmpegGetInputBufferPaddingSize();
  static native boolean ffmpegHasDecoder(String codecName);
  public static void main(String[] a) {
    for (String lib : a) { System.load(lib); System.out.println("loaded " + lib); }
    System.out.println("version=" + ffmpegGetVersion());
    System.out.println("padding=" + ffmpegGetInputBufferPaddingSize());
    for (String c : new String[] {"ac3","eac3","truehd","dca","mp3","flac","vc1","mpeg2video","no_such_codec"})
      System.out.println("hasDecoder(" + c + ")=" + ffmpegHasDecoder(c));
    FfmpegAudioDecoder d = new FfmpegAudioDecoder();
    long ctx = d.ffmpegInitialize("ac3", null, false, -1, -1);
    System.out.println("ffmpegInitialize(ac3) context " + (ctx != 0 ? "created" : "FAILED"));
    if (ctx != 0) d.ffmpegRelease(ctx);
  }
}
