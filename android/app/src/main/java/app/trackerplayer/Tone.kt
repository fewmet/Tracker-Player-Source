package app.trackerplayer

import android.content.Context
import android.os.Handler
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.common.Timeline
import androidx.media3.common.audio.AudioProcessor
import androidx.media3.common.audio.BaseAudioProcessor
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.Renderer
import androidx.media3.exoplayer.audio.*
import androidx.media3.exoplayer.mediacodec.MediaCodecAdapter
import androidx.media3.exoplayer.mediacodec.MediaCodecSelector
import androidx.media3.exoplayer.source.MediaSource
import app.trackerplayer.core.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.serialization.json.*
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder

/** The sound engine: src/main/c/bridge.c and apple/Core/Sources/Master. */
object Native {
    init { System.loadLibrary("master") }
    external fun size(): Int
    external fun start(master: ByteBuffer, rate: Float)
    external fun set(master: ByteBuffer, settings: ByteBuffer)
    external fun song(master: ByteBuffer, look: ByteBuffer?)
    external fun look(master: ByteBuffer, out: ByteBuffer)
    external fun run(master: ByteBuffer, from: ByteBuffer, at: Int, to: ByteBuffer, toAt: Int, frames: Int, sides: Int)
}

/** LabBand's mastering and the equalizer, between the decoder and the speaker. */
@OptIn(UnstableApi::class)
class Tone(private val known: (String) -> FloatArray?) : BaseAudioProcessor() {
    private fun room(bytes: Int) = ByteBuffer.allocateDirect(bytes).order(ByteOrder.nativeOrder())
    private fun floats(from: FloatArray) = room(from.size * 4).also { it.asFloatBuffer().put(from) }
    private val master = room(Native.size())
    private var settings = floats(SoundSettings().numbers)
    private var rate = 0
    private var song = ""
    private val before = LinkedHashMap<String, FloatArray>()

    @Synchronized fun set(numbers: FloatArray) { settings = floats(numbers); if (rate > 0) Native.set(master, settings) }
    private fun measured() = room(32).also { Native.look(master, it) }.asFloatBuffer().let { all -> FloatArray(8) { all[it] } }
    /** What was measured of a song that plays or just played: the sound here runs a little ahead of what is heard. */
    @Synchronized fun look(key: String) = if (key == song && rate > 0) measured() else before[key]

    /** The next sound belongs to another song. */
    @Synchronized fun begin(key: String) {
        if (rate > 0 && song.isNotEmpty()) { before.remove(song); before[song] = measured(); if (before.size > 4) before.remove(before.keys.first()) }
        song = key
        if (rate > 0) Native.song(master, known(key)?.let(::floats))
    }

    override fun onConfigure(sound: AudioProcessor.AudioFormat) = if (sound.encoding == C.ENCODING_PCM_16BIT && sound.channelCount <= 2) sound else AudioProcessor.AudioFormat.NOT_SET

    @Synchronized override fun onFlush(about: AudioProcessor.StreamMetadata) {
        if (rate == inputAudioFormat.sampleRate || inputAudioFormat.sampleRate <= 0) return // a seek: what was heard of the song still counts
        rate = inputAudioFormat.sampleRate
        Native.start(master, rate.toFloat())
        Native.set(master, settings)
        Native.song(master, known(song)?.let(::floats))
    }

    @Synchronized override fun queueInput(sound: ByteBuffer) {
        val bytes = sound.remaining()
        if (bytes == 0) return
        val from = if (sound.isDirect) sound else room(bytes).put(sound.duplicate()).apply { flip() }
        val out = replaceOutputBuffer(bytes)
        Native.run(master, from, from.position(), out, out.position(), bytes / inputAudioFormat.bytesPerFrame, inputAudioFormat.channelCount)
        sound.position(sound.limit())
        out.position(out.position() + bytes)
        out.flip()
    }
}

/** The player's own parts, with the engine in between and told which song each sound is of, also where one runs into the next. */
@OptIn(UnstableApi::class)
class ToneRenderers(context: Context, private val tone: Tone) : DefaultRenderersFactory(context) {
    override fun buildAudioSink(context: Context, floats: Boolean, speeds: Boolean): AudioSink =
        DefaultAudioSink.Builder(context).setEnableFloatOutput(false).setEnableAudioOutputPlaybackParameters(speeds).setAudioProcessors(arrayOf(tone)).build()

    override fun buildAudioRenderers(context: Context, more: Int, codecs: MediaCodecSelector, fallback: Boolean, sink: AudioSink, handler: Handler, listener: AudioRendererEventListener, out: ArrayList<Renderer>) {
        out += object : MediaCodecAudioRenderer(context, codecAdapterFactory, codecs, fallback, handler, listener, sink) {
            private val waiting = ArrayDeque<String>()
            private var going = false
            private fun key(id: MediaSource.MediaPeriodId): String {
                val at = timeline.getIndexOfPeriod(id.periodUid)
                return if (at < 0) "" else timeline.getWindow(timeline.getPeriod(at, Timeline.Period()).windowIndex, Timeline.Window()).mediaItem.mediaId
            }
            override fun onStreamChanged(formats: Array<Format>, start: Long, offset: Long, id: MediaSource.MediaPeriodId) {
                if (going) waiting += key(id) else { going = true; tone.begin(key(id)) }
                super.onStreamChanged(formats, start, offset, id)
            }
            override fun onProcessedStreamChange() { super.onProcessedStreamChange(); waiting.removeFirstOrNull()?.let(tone::begin) }
            override fun onPositionReset(at: Long, joining: Boolean, first: Boolean) { super.onPositionReset(at, joining, first); waiting.lastOrNull()?.let(tone::begin); waiting.clear() }
            override fun onDisabled() { super.onDisabled(); waiting.clear(); going = false }
        }
    }
}

/** What earlier plays measured, so that a song starts at the right loudness the next time. */
class Looks(context: Context) {
    private val file = File(context.noBackupFilesDir, "sound.json")
    private val all = java.util.concurrent.ConcurrentHashMap<String, FloatArray>().apply {
        runCatching { Json.parseToJsonElement(file.readText()).jsonObject }.getOrNull()?.forEach { (key, row) -> (row as? JsonArray)?.mapNotNull { (it as? JsonPrimitive)?.floatOrNull }?.takeIf { it.size == 8 }?.let { put(key, it.toFloatArray()) } }
    }
    fun of(key: String): FloatArray? = all[key]
    fun learn(key: String, look: FloatArray?, seconds: Double) {
        if (look == null || look.any { !it.isFinite() } || look[0] <= -50 || !SoundSettings.enough(look[7].toDouble(), seconds) || look[7] <= (all[key]?.get(7) ?: 0f) + 5) return
        if (all.size > 5000) all.clear()
        all[key] = look
        val text = JsonObject(all.mapValues { (_, row) -> JsonArray(row.map { JsonPrimitive(Math.round(it * 1000) / 1000.0) }) }).toString()
        model.scope.launch(Dispatchers.IO) { runCatching { val fresh = File(file.path + ".new"); fresh.writeText(text); fresh.renameTo(file) } }
    }
}
