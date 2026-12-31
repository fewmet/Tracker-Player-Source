package app.trackerplayer

import androidx.compose.runtime.*
import app.trackerplayer.core.*
import kotlinx.coroutines.*
import kotlinx.serialization.json.*

/** Finds the words of the playing song and when each is sung. */
class LyricsModel(private val app: AppModel) {
    var timed by mutableStateOf<TimedLyrics?>(null); private set
    var plain by mutableStateOf(""); private set
    var title by mutableStateOf(""); private set
    /** A line for the listener: what is being looked up, what is missing, why nothing follows. */
    var note by mutableStateOf(""); private set
    var link by mutableStateOf<String?>(null); private set
    /** Where the words come from, when that needs saying. */
    var credit by mutableStateOf(""); private set
    var canRetry by mutableStateOf(false); private set
    var shift by mutableDoubleStateOf(0.0); private set

    private var open = false
    private var shownFor: String? = null
    private var job: Job? = null
    private var data: JsonObject? = null
    private var times: JsonObject? = null
    private var fileSeconds = 0.0

    fun setOpen(on: Boolean) { open = on; if (on) app.current?.let(::load) }
    fun songChanged(song: Song) {
        job?.cancel()
        shownFor = null
        timed = null; plain = ""; title = ""; link = null; note = ""; credit = ""
        if (open) load(song)
    }
    fun retry() { shownFor = null; app.current?.let(::load) }

    /** For a downloaded song: everything the page needs, to show it without a connection. Null when it should be asked for again. */
    suspend fun fetch(song: Song): JsonObject? {
        silent = song
        shownFor = null
        load(song)
        job?.join()
        return if (data != null) pack() else if (canRetry || app.offline) null else buildJsonObject { put("none", true) }
    }
    private var silent: Song? = null
    private fun pack() = buildJsonObject { put("seconds", fileSeconds); data?.let { put("data", it) }; times?.let { put("times", it) } }
    private suspend fun take(kept: JsonObject, song: Song) {
        data = kept["data"] as? JsonObject; times = kept["times"] as? JsonObject; fileSeconds = kept.number("seconds")
        show(song, listening = false)
    }

    private suspend fun ask(path: String): Reply = app.site.send(path)
    private fun JsonObject.number(key: String) = (this[key] as? JsonPrimitive)?.doubleOrNull ?: 0.0

    private fun load(song: Song) {
        if (shownFor == song.key) return
        shownFor = song.key
        job?.cancel()
        timed = null; plain = ""; link = null; credit = ""; canRetry = false; data = null; times = null; fileSeconds = 0.0
        title = songHeading(song, app.titles)
        note = "Looking up the lyrics…"
        job = app.scope.launch {
            val kept = if (silent == null) withContext(Dispatchers.IO) { app.downloads.lyrics(song) }?.takeIf { it["data"] is JsonObject } else null
            if (kept != null && (kept["times"] is JsonObject || app.offline)) return@launch take(kept, song)
            val file = FILE.matchEntire(song.link)?.groupValues
            val kind = file?.get(1)?.lowercase()
            val id = file?.get(2)
            val (reply, length, saved) = coroutineScope {
                val words = async { ask("/lyrics?title=${encode(song.name)}&artist=${encode(app.artistOf(song))}&versions=1") }
                val length = async { if (kind == "stream") ask("/song-length/$id").json.number("seconds") else 0.0 }
                val saved = async { if (id != null) ask("/lyric-times/${if (kind == "stream") "" else "$kind-"}$id.json").takeIf { it.ok && it.text.startsWith("{") }?.json else null }
                Triple(words.await(), length.await(), saved.await())
            }
            val found = reply.json
            if (!reply.ok) { if (kept != null) return@launch take(kept, song); note = reply.error; canRetry = true; shownFor = null; return@launch }
            if ((found["found"] as? JsonPrimitive)?.booleanOrNull != true) {
                note = found.text("reason").ifEmpty { "No lyrics found." }
                link = found.text("url").ifEmpty { "https://genius.com/search?q=${encode("${app.artistOf(song)} ${found.text("query").ifEmpty { song.name }}")}" }
                return@launch
            }
            val page = found.text("embedId")
            data = if (page.isEmpty()) found else JsonObject(found + ("lyrics" to JsonPrimitive(genius(page))))
            times = saved
            fileSeconds = length
            settle()
            show(song, listening = false)
            if (saved == null && id != null) listen(song, kind!!, id)
            if (silent == null && app.downloads.has(song)) app.downloads.keep(pack(), song)
        }
    }

    /** The words on a Genius page, from the script Genius has for showing them elsewhere. */
    private suspend fun genius(page: String): String {
        if (!page.all(Char::isDigit)) return ""
        val reply = ask("https://genius.com/songs/$page/embed.js")
        return if (reply.ok) geniusLyrics(reply.text) else ""
    }

    private val length get() = if (fileSeconds > 0) fileSeconds else silent?.let { trackSeconds(it.length).toDouble() } ?: app.fileSeconds

    /** A song can have several versions with other words: keeps the lyrics that are sung in this one. */
    private suspend fun settle() {
        val found = data ?: return
        val ears = LyricFiles.ears(times) ?: return
        fun from(words: String, source: String) = JsonObject(mapOf("lyrics" to words, "source" to source, "embedId" to "", "url" to "").mapValues { JsonPrimitive(it.value) })
        val all = mutableListOf(found)
        (found["others"] as? JsonArray).orEmpty().mapNotNullTo(all) { (it as? JsonPrimitive)?.contentOrNull?.let { words -> from(words, "lrclib") } }
        suspend fun choose() = withContext(Dispatchers.Default) { chooseLyrics(all.map { it.text("lyrics") }, ears, length) }
        var best = choose()
        for (page in (found["embeds"] as? JsonArray).orEmpty().mapNotNull { it as? JsonObject }) {
            if ((best?.score ?: 0.0) >= 0.4) break
            if (page.text("embedId") == found.text("embedId")) continue
            val words = genius(page.text("embedId"))
            if (words.isEmpty()) continue
            all += JsonObject(page + ("lyrics" to JsonPrimitive(words)))
            best = choose()
        }
        val fit = best
        if (fit != null) data = JsonObject(found + all[fit.index] + ("lyrics" to JsonPrimitive(fit.text)))
        else if ((found["synced"] as? JsonArray).orEmpty().none { length <= 0 || kotlin.math.abs(((it as? JsonObject)?.number("duration") ?: -100.0) - length) <= 3 })
            heardLyrics(ears.firstOrNull().orEmpty()).takeIf { it.isNotEmpty() }?.let { data = JsonObject(found + from(it, "heard")) }
    }

    /** The first time anyone opens a song's lyrics the site listens to the song, which takes a few seconds. */
    private suspend fun listen(song: Song, kind: String, id: String) {
        val until = System.currentTimeMillis() + 3 * 60 * 1000
        while (System.currentTimeMillis() < until) {
            val reply = ask("/lyric-ears/$kind/$id")
            val state = if (reply.ok) reply.json.text("state") else if (reply.status in 1..499) "none" else "listening"
            if (state == "ready") { times = reply.json; settle(); return show(song, listening = false) }
            if (state != "listening") break
            if (timed == null && reply.ok) note = LISTENING
            delay(1500)
        }
        if (timed == null) show(song, listening = false)
    }

    private suspend fun show(song: Song, listening: Boolean) {
        val found = data ?: return
        val length = length
        val result = withContext(Dispatchers.Default) { LyricFiles.time(found, length, times) }
        plain = found.text("lyrics")
        timed = result.takeIf { it.rows.isNotEmpty() }
        shift = app.store[shiftKey(song)]?.toDoubleOrNull() ?: 0.0
        val source = found.text("source")
        link = if (source == "genius") found.text("url").ifEmpty { "https://genius.com" } else null
        credit = when (source) { "genius" -> "Words from Genius"; "heard" -> "Written down by ear, so some words can be wrong"; else -> "" }
        canRetry = plain.isEmpty()
        val others = (found["synced"] as? JsonArray).orEmpty().mapNotNull { (it as? JsonObject)?.number("duration") }.joinToString(", ") { clock(it) }
        note = when {
            timed != null -> ""
            listening -> LISTENING
            plain.isEmpty() -> "The words didn't load from Genius."
            times?.containsKey("ears") == true -> "These lyrics don't match what is sung in this version, so they can't follow it."
            others.isEmpty() -> "These lyrics aren't timed yet, so they can't follow the song."
            else -> "Not synced: this file is ${clock(length)}, and the timed lyrics are for $others."
        }
    }

    private fun shiftKey(song: Song) = "lyricsShift${if (timed?.exact == true) "Exact" else ""}:${song.key}"
    fun nudge(by: Double) {
        val song = app.current ?: return
        shift = Math.round((shift + by) * 10) / 10.0
        app.store[shiftKey(song)] = if (shift == 0.0) null else shift.toString()
    }
    /** The song's time as the lyrics see it. */
    val time get() = app.filePosition + (if (timed?.exact == true) 0.04 else 0.12) + shift
    fun skipTo(row: LyricRow) = app.seekInFile(row.t - shift)

    private companion object {
        val FILE = Regex("/(stream|imgur|pixeldrain|exoshare)/([\\w-]+)", RegexOption.IGNORE_CASE)
        const val LISTENING = "Listening to the song to time these lyrics. They start following in a moment."
    }
}
