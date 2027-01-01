package app.trackerplayer

import android.content.Context
import android.text.format.Formatter
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.media3.common.util.UnstableApi
import app.trackerplayer.core.*
import coil3.SingletonImageLoader
import kotlinx.coroutines.*
import kotlinx.serialization.json.*
import okhttp3.Request
import java.io.File
import java.io.IOException
import java.security.MessageDigest

const val DOWNLOADS = "downloads"
fun size(bytes: Long): String = Formatter.formatShortFileSize(model.app, bytes)

/** Songs kept in the app for playing without a connection, each with its cover and its lyrics. The files are the site's own, untouched. */
class Downloads(context: Context, private val app: AppModel) {
    class Item(val song: Song, val file: String, val bytes: Long, val at: Long, val coverUrl: String)

    // not backed up: they can be downloaded again
    private val folder = File(context.noBackupFilesDir, "downloads").apply { mkdirs() }
    private val index = File(folder, "index.json")
    var items by mutableStateOf<List<Item>>(emptyList()); private set
    var waiting by mutableStateOf<List<Song>>(emptyList()); private set
    /** How much of the song that is coming in is there, 0..1. */
    var part by mutableFloatStateOf(0f); private set
    /** Everything in the folder: songs, covers and lyrics. */
    var bytes by mutableLongStateOf(0); private set
    private var byKey by mutableStateOf<Map<String, Item>>(emptyMap())
    private var covers = emptyMap<String, File>()
    private var job: Job? = null
    private var words: Job? = null
    private val reader by lazy { LyricsModel(app) }

    init {
        folder.listFiles { file -> file.name.endsWith(".half") }?.forEach { it.delete() }
        val saved = runCatching { Json.parseToJsonElement(index.readText()).jsonObject }.getOrNull()
        items = (saved?.get("items") as? JsonArray).orEmpty().mapNotNull { it as? JsonObject }.mapNotNull { one ->
            val song = one["song"] as? JsonObject ?: return@mapNotNull null
            val file = one.text("file").takeIf { it.isNotEmpty() && File(folder, it).exists() } ?: return@mapNotNull null
            Item(Song(song), file, one.text("bytes").toLongOrNull() ?: 0, one.text("at").toLongOrNull() ?: 0, one.text("cover"))
        }
        waiting = (saved?.get("waiting") as? JsonArray).orEmpty().mapNotNull { (it as? JsonObject)?.let(::Song) }
        sort()
    }

    private fun name(text: String) = MessageDigest.getInstance("SHA-1").digest(text.toByteArray()).joinToString("") { "%02x".format(it) }
    private fun words(song: Song) = File(folder, name(song.key) + ".lyrics")
    private fun picture(url: String) = File(folder, name(url) + ".cover")
    private fun sort() {
        byKey = items.associateBy { it.song.key }
        covers = items.map { it.coverUrl }.filter { it.isNotEmpty() }.distinct().map { it to picture(it) }.filter { it.second.exists() }.flatMap { (url, file) -> listOf(url to file, largeCover(url) to file) }.toMap()
        bytes = folder.listFiles()?.sumOf { it.length() } ?: 0
    }
    private fun write(file: File, text: String) = runCatching { val half = File(file.path + ".half"); half.writeText(text); half.renameTo(file) }
    private fun save() {
        write(index, buildJsonObject {
            put("items", JsonArray(items.map { buildJsonObject { put("song", it.song.raw); put("file", it.file); put("bytes", it.bytes); put("at", it.at); put("cover", it.coverUrl) } }))
            put("waiting", JsonArray(waiting.map { it.raw }))
        }.toString())
        sort()
    }

    fun has(song: Song) = song.key in byKey
    fun isWaiting(song: Song) = song in waiting
    fun file(song: Song) = file(song.key)
    fun file(key: String) = byKey[key]?.let { File(folder, it.file) }
    fun coverUrl(song: Song) = byKey[song.key]?.coverUrl ?: ""
    fun cover(url: String) = covers[url]
    fun lyrics(song: Song): JsonObject? = if (has(song)) runCatching { Json.parseToJsonElement(words(song).readText()).jsonObject }.getOrNull() else null
    fun keep(lyrics: JsonObject, song: Song) { if (has(song)) { write(words(song), lyrics.toString()); sort() } }

    fun add(songs: List<Song>) {
        // the name of the artist goes along: without a connection its tracker may not be open
        val new = songs.filter { can(it) && !has(it) && !isWaiting(it) }.map { Song(JsonObject(it.raw + ("artistName" to JsonPrimitive(app.artistOf(it))))) }.distinct()
        if (new.isEmpty()) return app.say(if (songs.size == 1) "There is no file to download for this song." else "Every song here that has a file is downloaded.")
        waiting = waiting + new
        app.say(if (new.size == 1) "Downloading ${songHeading(new[0], app.titles)}" else "Downloading ${count(new.size, "song")}")
        save()
        run()
    }
    private fun stop() { job?.cancel(); job = null }
    fun remove(song: Song) {
        val at = waiting.indexOf(song)
        if (at >= 0) { waiting = waiting - song; if (at == 0) { stop(); run() } }
        byKey[song.key]?.let { item ->
            items = items.filter { it !== item }
            File(folder, item.file).delete()
            words(item.song).delete()
            if (items.none { it.coverUrl == item.coverUrl }) picture(item.coverUrl).delete()
        }
        save()
    }
    fun removeAll() {
        stop()
        waiting = emptyList(); items = emptyList()
        folder.listFiles()?.forEach { it.delete() }
        save()
    }

    /** One song after the other. What did not finish goes on when the app opens again or the connection comes back. */
    fun run() {
        if (job == null && waiting.isNotEmpty() && !app.offline) job = app.scope.launch {
            while (true) {
                val song = waiting.firstOrNull() ?: break
                part = 0f
                val problem = fetch(song)
                if (problem == OFFLINE) break
                waiting = waiting - song
                save()
                if (problem != null) app.say("${songHeading(song, app.titles)}: $problem")
                readLyrics()
            }
            job = null
        }
        readLyrics()
    }

    private suspend fun get(address: String, to: File, told: (Float) -> Unit = {}): String? = withContext(Dispatchers.IO) {
        try {
            app.site.http.newCall(Request.Builder().url(address).build()).execute().use { reply ->
                if (reply.code != 200) return@withContext "the server answered ${reply.code}, so it wasn't downloaded."
                val whole = reply.body.contentLength()
                var got = 0L
                to.outputStream().use { out ->
                    val room = ByteArray(64 * 1024)
                    val from = reply.body.byteStream()
                    while (true) {
                        ensureActive()
                        val n = from.read(room)
                        if (n < 0) break
                        out.write(room, 0, n)
                        got += n
                        if (whole > 0) told(got.toFloat() / whole)
                    }
                }
                if (got == 0L || whole > 0 && got != whole) "the file didn't arrive whole. Try again." else null
            }
        } catch (err: IOException) {
            when { app.offline -> OFFLINE; folder.usableSpace < 20_000_000 -> "there is not enough free space."; else -> "the connection dropped. Try again." }
        }
    }
    private suspend fun fetch(song: Song): String? {
        val half = File(folder, name(song.key) + ".half")
        try {
            get(Site.address(song.link), half) { part = it }?.let { return it }
            val kind = withContext(Dispatchers.IO) { audioKind(half.inputStream().use { from -> ByteArray(12).let { it.copyOf(maxOf(from.read(it), 0)) } }) } ?: return "that link holds no song file."
            val bytes = half.length()
            val cover = app.coverFor(song.era, song)
            if (cover.isNotEmpty() && !picture(cover).exists()) {
                val new = File(folder, name(cover) + ".half")
                for (url in listOf(largeCover(cover), cover).distinct()) if (get(Site.address(url), new) == null) { new.renameTo(picture(cover)); break }
                new.delete()
            }
            val file = File(folder, name(song.key) + "." + kind)
            if (!half.renameTo(file)) return "it couldn't be saved."
            items = listOf(Item(song, file.name, bytes, System.currentTimeMillis() / 1000, cover)) + items
            return null
        } finally { half.delete() }
    }
    /** The lyrics come after the song, since the site may have to listen to it first. */
    private fun readLyrics() {
        if (words != null || app.offline) return
        words = app.scope.launch {
            val tried = HashSet<String>()
            while (!app.offline) {
                val item = items.firstOrNull { it.song.key !in tried && !words(it.song).exists() } ?: break
                tried += item.song.key
                reader.fetch(item.song)?.let { keep(it, item.song) }
            }
            words = null
        }
    }

    companion object {
        private const val OFFLINE = "offline"
        fun can(song: Song) = song.unavailable.isEmpty() && song.link.startsWith("/")
    }
}

/** What is only kept to show or start faster: songs played lately, covers and moving covers. */
@androidx.annotation.OptIn(UnstableApi::class)
private object Kept {
    private fun moving(context: Context) = File(context.cacheDir, "moving").listFiles().orEmpty()
    suspend fun size(context: Context) = withContext(Dispatchers.IO) { model.playback.cache.cacheSpace + (SingletonImageLoader.get(context).diskCache?.size ?: 0) + moving(context).sumOf { it.length() } }
    suspend fun clear(context: Context) = withContext(Dispatchers.IO) {
        val playing = model.current?.let { Site.address(it.link) }
        model.playback.cache.keys.toList().filter { it != playing }.forEach(model.playback.cache::removeResource)
        SingletonImageLoader.get(context).diskCache?.clear()
        moving(context).forEach { it.delete() }
    }
}

/** The downloaded songs, what they take up, and ways to make room. */
@Composable fun DownloadsScreen() {
    val nav = LocalNav.current
    val context = LocalContext.current
    val down = model.downloads
    var order by remember { mutableStateOf(model.store["app.downloadsOrder"] ?: "new") }
    var kept by remember { mutableLongStateOf(0) }
    LaunchedEffect(down.bytes) { kept = Kept.size(context) }
    val songs = remember(down.items, order) { when (order) { "big" -> down.items.sortedByDescending { it.bytes }; "name" -> down.items.sortedBy { searchText(it.song.name) }; else -> down.items } }
    fun play(song: Song?, shuffled: Boolean?) = model.playFrom(Playlist(buildJsonObject { put("id", DOWNLOADS); put("name", "Downloads"); put("songs", JsonArray(songs.map { it.song.raw })) }), song, shuffled)
    LazyColumn(Modifier.fillMaxSize().testTag("downloads"), contentPadding = PaddingValues(bottom = 24.dp)) {
        item("top") {
            SheetTop("Downloads", if (down.items.isEmpty()) "Plays without a connection" else "${count(down.items.size, "song")} · ${size(down.bytes)}", "Library" to { nav.playlist = null }, close = { nav.open = false })
            Column(Modifier.padding(21.dp, 0.dp, 21.dp, 12.dp), Arrangement.spacedBy(18.dp)) {
                if (songs.isNotEmpty()) PlayRow({ play(null, false) }, { play(null, true) })
                SetGroup("Storage") {
                    fact("Downloaded songs", size(down.bytes))
                    if (model.edits.count > 0) fact("Edited songs", "${model.edits.count} · ${size(model.edits.bytes)}")
                    row { Row(Modifier.fillMaxWidth().heightIn(min = 60.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
                        RowText("Kept songs and covers", "${size(kept)}. They load again when needed", Modifier.weight(1f))
                        SmallPill("Clear", Modifier.testTag("clear-kept")) { model.scope.launch { Kept.clear(context); kept = Kept.size(context); model.say("Kept songs and covers cleared") } }
                    } }
                    fact("Free on this phone", size(context.noBackupFilesDir.usableSpace))
                    if (down.items.size > 1) picks("Order", order, listOf("new" to "Newest first", "big" to "Largest first", "name" to "By title")) { order = it; model.store["app.downloadsOrder"] = it }
                    if (down.items.isNotEmpty()) row {
                        Box(Modifier.fillMaxWidth().press { nav.ask = Ask("Remove All Downloads?", "${count(down.items.size, "song")} and their lyrics will be removed from this phone. Your playlists stay.", "Remove", danger = true) { down.removeAll(); model.say("Downloads removed") } }.testTag("remove-downloads").heightIn(min = 51.dp), Alignment.CenterStart) { Text("Remove all downloads", color = tagColor("snippet"), style = type(15, 500)) }
                    }
                }
            }
        }
        items(down.waiting, { "w" + it.key }) { song ->
            SongRow(song, cover = true, showEra = true, end = {
                Text(if (song == down.waiting.firstOrNull()) "${(down.part * 100).toInt()}%" else "Waiting", color = look.muted, style = type(12.5))
                RoundBtn(R.drawable.i_close, "Stop downloading", size = 44.dp, drawing = 14.dp, tint = look.muted) { down.remove(song) }
            }) { model.playOne(song) }
        }
        if (down.items.isEmpty() && down.waiting.isEmpty()) item { EmptyNote("Nothing downloaded yet.\nTap the three dots by a song, then Download for offline.") }
        items(songs, { it.song.key }) { item ->
            SongRow(item.song, cover = true, showEra = true, end = {
                Text(size(item.bytes), color = look.muted, style = type(12.5))
                Box(Modifier.press { nav.sheet = Sheet.SongMenu(item.song, null) }.size(44.dp), Alignment.Center) { Pic(R.drawable.i_more, 18.dp, look.muted, "More for ${songHeading(item.song, model.titles)}") }
            }) { play(item.song, null) }
        }
    }
}
private fun Rows.fact(name: String, value: String) = row { Row(Modifier.fillMaxWidth().heightIn(min = 51.dp).semantics(mergeDescendants = true) {}, Arrangement.spacedBy(14.dp), Alignment.CenterVertically) { RowText(name, null, Modifier.weight(1f)); Text(value, color = look.muted, style = type(15)) } }
