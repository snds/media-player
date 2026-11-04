package design.snds.hls

import android.app.Activity
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.view.SurfaceView
import androidx.annotation.OptIn
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.Tracks
import androidx.media3.common.VideoSize
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer

private const val TAG = "HLSPROBE"

/** SRV-002 spike: plays each URL in ExoPlayer and logs what it selected and whether it ran. */
@OptIn(UnstableApi::class)
class MainActivity : Activity() {
    private val handler = Handler(Looper.getMainLooper())
    private lateinit var surface: SurfaceView
    private var urls = listOf<String>()
    private var index = 0
    private var player: ExoPlayer? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        surface = SurfaceView(this)
        setContentView(surface)
        urls = intent.getStringExtra("urls")!!.split(",")
        next()
    }

    private fun next() {
        player?.release()
        if (index >= urls.size) { Log.i(TAG, "PROBE-DONE"); return }
        val url = urls[index++]
        Log.i(TAG, "=== $url")
        val p = ExoPlayer.Builder(this).build()
        player = p
        p.setVideoSurfaceView(surface)
        p.volume = 0f
        p.addListener(object : Player.Listener {
            override fun onTracksChanged(tracks: Tracks) {
                for (g in tracks.groups) for (i in 0 until g.length) {
                    val f = g.getTrackFormat(i)
                    val support = g.isTrackSupported(i)
                    Log.i(TAG, "track ${f.sampleMimeType} codecs=${f.codecs} ${f.width}x${f.height} ch=${f.channelCount} color=${f.colorInfo?.toLogString()} selected=${g.isTrackSelected(i)} support=$support")
                }
            }
            override fun onVideoSizeChanged(size: VideoSize) { Log.i(TAG, "video size ${size.width}x${size.height}") }
            override fun onRenderedFirstFrame() { Log.i(TAG, "first frame rendered") }
            override fun onPlayerError(e: PlaybackException) {
                Log.i(TAG, "error ${e.errorCodeName}: ${e.cause?.message?.take(120)}")
                handler.post { next() }
            }
        })
        p.setMediaItem(MediaItem.fromUri(url))
        p.prepare()
        p.play()
        val current = p
        handler.postDelayed({
            if (player === current) {
                Log.i(TAG, "position ${current.currentPosition} ms, state ${current.playbackState}, dropped ${current.videoDecoderCounters?.droppedBufferCount}, decoder ${current.videoFormat?.sampleMimeType}")
                next()
            }
        }, 15000)
    }
}
