package androidx.media3.decoder.ffmpeg;
import androidx.media3.decoder.SimpleDecoderOutputBuffer;
import java.nio.ByteBuffer;
/* Host smoke test only: same native method shapes so JNI_OnLoad can register them. No decoding here. */
public final class FfmpegAudioDecoder {
  native long ffmpegInitialize(String codecName, byte[] extraData, boolean outputFloat, int rawSampleRate, int rawChannelCount);
  native int ffmpegDecode(long context, ByteBuffer inputData, int inputSize, SimpleDecoderOutputBuffer out, ByteBuffer outputData, int outputSize);
  native int ffmpegGetChannelCount(long context);
  native int ffmpegGetSampleRate(long context);
  native long ffmpegReset(long context, byte[] extraData);
  native void ffmpegRelease(long context);
  ByteBuffer growOutputBuffer(SimpleDecoderOutputBuffer b, int size) { return ByteBuffer.allocateDirect(size); }
}
