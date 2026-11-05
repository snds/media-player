package design.snds.spike.mpv;

import android.app.Activity;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.HandlerThread;
import android.system.Os;
import android.system.OsConstants;
import android.util.Log;
import androidx.media3.common.C;
import androidx.media3.common.Format;
import androidx.media3.common.MediaItem;
import androidx.media3.common.PlaybackException;
import androidx.media3.common.Player;
import androidx.media3.decoder.ffmpeg.FfmpegAudioRenderer;
import androidx.media3.decoder.ffmpeg.FfmpegLibrary;
import androidx.media3.exoplayer.DecoderCounters;
import androidx.media3.exoplayer.ExoPlayer;
import androidx.media3.exoplayer.Renderer;
import androidx.media3.exoplayer.audio.AudioRendererEventListener;
import androidx.media3.exoplayer.audio.AudioSink;
import androidx.media3.exoplayer.audio.DefaultAudioSink;
import androidx.media3.exoplayer.audio.ForwardingAudioSink;
import java.io.File;
import java.io.FileWriter;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

/** Runs the AND-002 checks once on a background thread. Results go to external files and logcat. */
public final class MainActivity extends Activity {
    private static final String TAG = "SPIKE";
    private File dir;
    private FileWriter out;

    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        dir = getExternalFilesDir(null);
        new Thread(this::runAll, "spike").start();
    }

    private void say(String s) {
        Log.i(TAG, s);
        try { out.write(s + "\n"); out.flush(); } catch (Exception ignored) { }
    }

    private void runAll() {
        try {
            out = new FileWriter(new File(dir, "spike.txt"));
            String m = getIntent().getStringExtra("media");
            String o = new File(dir, "out").getPath() + "/";
            new File(o).mkdirs();
            say("DEVICE sdk=" + Build.VERSION.SDK_INT + " model=" + Build.MODEL + " abi=" + Build.SUPPORTED_ABIS[0]
                + " abilist=" + String.join(",", Build.SUPPORTED_ABIS) + " pagesize=" + Os.sysconf(OsConstants._SC_PAGESIZE)
                + " nativeLibDir=" + getApplicationInfo().nativeLibraryDir);

            // Media3's wrapper loads first, through Media3's own class, then libmpv through ours.
            say("MEDIA3 isAvailable=" + FfmpegLibrary.isAvailable() + " version=" + FfmpegLibrary.getVersion()
                + " padding=" + FfmpegLibrary.getInputBufferPaddingSize());
            say(Native.licences());
            say(Native.decoders());
            say("MAPPED_AFTER_LOAD\n" + Native.mapped());

            probe("mpeg2", m + "mpeg2_10s.ts", o + "x", "play", "auto");
            probe("ass_font", m + "ass_font_10s.mkv", o + "x", "play", "1");
            probe("styled", m + "styled_10s.mkv", o + "x", "play", "1");
            probe("still_with", m + "styled_10s.mkv", o + "with", "still=1.0", "1");
            probe("still_without", m + "styled_10s.mkv", o + "without", "still=1.0", "no");
            // Added for the 16 KB run: every frame, no clock, so a busy machine can't change the hashes.
            probe("mpeg2_exact", m + "mpeg2_10s.ts", o + "x", "exact", "auto");
            probe("ass_font_exact", m + "ass_font_10s.mkv", o + "x", "exact", "1");
            probe("styled_exact", m + "styled_10s.mkv", o + "x", "exact", "1");

            media3("ac3_alone", m + "ac3_10s.mkv");
            media3("truehd_alone", m + "truehd.mkv");

            // Both engines at once, in this one process.
            Thread mpv = new Thread(() -> probe("mpeg2_with_media3", m + "mpeg2_10s.ts", o + "x", "play", "auto"));
            CountDownLatch media3Done = new CountDownLatch(1);
            new Thread(() -> {
                try { media3("ac3_with_mpv", m + "ac3_10s.mkv"); } catch (Exception x) { say("MEDIA3 ac3_with_mpv threw " + x); }
                media3Done.countDown();
            }).start();
            mpv.start();
            Thread.sleep(5000);
            say("MAPPED_WHILE_BOTH_PLAY\n" + Native.mapped());
            mpv.join();
            media3Done.await(90, TimeUnit.SECONDS);
            say("SPIKE-DONE");
        } catch (Throwable t) {
            say("SPIKE-FAILED " + Log.getStackTraceString(t));
        }
    }

    private void probe(String name, String file, String prefix, String mode, String sid) {
        File log = new File(dir, "out/" + name + ".txt");
        int rc = Native.probe(file, prefix, mode, sid, log.getPath());
        say("PROBE " + name + " rc=" + rc);
    }

    /** Plays a file through Media3's own FfmpegAudioRenderer and counts what its decoder produced. */
    private void media3(String name, String path) throws Exception {
        CountDownLatch done = new CountDownLatch(1);
        Stats st = new Stats();
        HandlerThread ht = new HandlerThread("exo-" + name);
        ht.start();
        Handler h = new Handler(ht.getLooper());
        ExoPlayer[] holder = new ExoPlayer[1];
        h.post(() -> {
            ExoPlayer p = new ExoPlayer.Builder(this, (eh, v, a, t, mo) -> {
                AudioSink sink = new CountingSink(new DefaultAudioSink.Builder(this).build(), st);
                AudioRendererEventListener l = new AudioRendererEventListener() {
                    @Override public void onAudioDecoderInitialized(String decoderName, long ms, long dur) { st.decoderName = decoderName; }
                    @Override public void onAudioDisabled(DecoderCounters c) { c.ensureUpdated(); st.queued = c.queuedInputBufferCount; st.rendered = c.renderedOutputBufferCount; done.countDown(); }
                };
                return new Renderer[] {new FfmpegAudioRenderer(eh, l, sink)};
            }).setLooper(ht.getLooper()).build();
            holder[0] = p;
            p.addListener(new Player.Listener() {
                @Override public void onPlaybackStateChanged(int s) { if (s == Player.STATE_ENDED) { st.ended = true; p.stop(); } }
                @Override public void onPlayerError(PlaybackException e) { st.error = e.getErrorCodeName() + " " + e.getMessage(); done.countDown(); }
            });
            p.setMediaItem(MediaItem.fromUri(android.net.Uri.fromFile(new File(path))));
            p.prepare();
            p.play();
        });
        boolean finished = done.await(60, TimeUnit.SECONDS);
        h.post(() -> { if (holder[0] != null) holder[0].release(); });
        Thread.sleep(300);
        ht.quitSafely();
        say("MEDIA3 " + name + " finished=" + finished + " ended=" + st.ended + " decoder=" + st.decoderName + " error=" + st.error
            + " queuedInputBuffers=" + st.queued + " renderedOutputBuffers=" + st.rendered
            + " pcmEncoding=" + st.encoding + " channels=" + st.channels + " rate=" + st.rate
            + " framesDecoded=" + st.pcmFrames + " seconds=" + (st.rate > 0 ? String.format(java.util.Locale.ROOT, "%.3f", st.pcmFrames / (double) st.rate) : "?")
            + " peak=" + st.peak + " nonZeroSamples=" + st.nonZero);
    }

    private static final class Stats {
        volatile String decoderName, error;
        volatile boolean ended;
        volatile int queued, rendered, channels, rate, encoding;
        volatile long pcmFrames, nonZero;
        volatile double peak;
        long lastPts = C.TIME_UNSET;
    }

    private static final class CountingSink extends ForwardingAudioSink {
        private final Stats st;
        CountingSink(AudioSink s, Stats st) { super(s); this.st = st; }
        @Override public void configure(AudioSinkConfig cfg) throws ConfigurationException {
            Format f = cfg.format;
            st.channels = f.channelCount; st.rate = f.sampleRate; st.encoding = f.pcmEncoding;
            super.configure(cfg);
        }
        @Override public boolean handleBuffer(ByteBuffer b, long pts, int count) throws InitializationException, WriteException {
            if (pts != st.lastPts) {
                st.lastPts = pts;
                ByteBuffer d = b.duplicate().order(ByteOrder.LITTLE_ENDIAN);
                int bytes = d.remaining();
                if (st.encoding == C.ENCODING_PCM_FLOAT) {
                    while (d.remaining() >= 4) { float v = Math.abs(d.getFloat()); if (v > 0) st.nonZero++; if (v > st.peak) st.peak = v; }
                    st.pcmFrames += bytes / 4 / Math.max(1, st.channels);
                } else if (st.encoding == C.ENCODING_PCM_32BIT) {
                    while (d.remaining() >= 4) { double v = Math.abs((double) d.getInt() / Integer.MAX_VALUE); if (v > 0) st.nonZero++; if (v > st.peak) st.peak = v; }
                    st.pcmFrames += bytes / 4 / Math.max(1, st.channels);
                } else if (st.encoding == C.ENCODING_PCM_16BIT) {
                    while (d.remaining() >= 2) { double v = Math.abs(d.getShort() / 32768.0); if (v > 0) st.nonZero++; if (v > st.peak) st.peak = v; }
                    st.pcmFrames += bytes / 2 / Math.max(1, st.channels);
                }
            }
            return super.handleBuffer(b, pts, count);
        }
    }
}
