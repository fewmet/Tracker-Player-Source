package app.trackerplayer

import android.annotation.SuppressLint
import android.content.Context
import android.util.Base64
import android.view.ViewGroup
import android.webkit.*
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import app.trackerplayer.core.*
import kotlinx.coroutines.*
import kotlinx.serialization.json.*
import okhttp3.Request
import java.io.File
import java.security.MessageDigest

/** Songs people edited: which parts stay, and the finished sound that plays in place of the file. The file itself stays as it is. With an account the parts follow it ([EditSync]), and every device makes the sound itself. */
class Edits(context: Context, private val app: AppModel) {
    private class Kept(val mine: EditSync.Mine, val file: String) { val edit get() = mine.edit }

    private val folder = File(context.noBackupFilesDir, "edits").apply { mkdirs() }
    private val index = File(folder, "index.json")
    private var items by mutableStateOf<Map<String, Kept>>(emptyMap())
    val count get() = items.size
    var bytes by mutableLongStateOf(0); private set

    init {
        items = runCatching { Json.parseToJsonElement(index.readText()).jsonObject }.getOrNull().orEmpty().mapNotNull { (key, raw) ->
            val one = raw as? JsonObject ?: return@mapNotNull null
            val edit = SongEdit.of(one.text("edit")) ?: return@mapNotNull null
            one.text("file").takeIf { File(folder, it).exists() }?.let { key to Kept(EditSync.Mine(one.text("link"), edit, (one["changed"] as? JsonPrimitive)?.longOrNull), it) }
        }.toMap()
        sum()
    }
    private fun sum() { bytes = items.values.sumOf { File(folder, it.file).length() } }

    fun of(song: Song?) = song?.let { items[it.key]?.edit }
    fun file(song: Song) = items[song.key]?.let { File(folder, it.file) }
    /** Where a finished sound comes in. One [made] for another device's edit must not get into what the listener saves at that moment. */
    fun half(made: Boolean) = File(folder, if (made) "made.half" else "new.half")

    /** Keeps what the listener made, with the sound that came in, or takes the edit of the song away when there is none. */
    fun keep(song: Song, edit: SongEdit?) {
        val now = System.currentTimeMillis()
        put(song.key, song.link, edit, now, false)
        // other devices have to hear that an edit is gone
        gone = if (edit == null && app.store["app.editsAccount"] != null) gone + (song.key to EditSync.Gone(song.link, now)) else gone - song.key
        app.scope.launch { sync() }
    }
    private fun put(key: String, link: String, edit: SongEdit?, changed: Long, made: Boolean) {
        val at = if (key == app.current?.key) of(app.current)?.toFile(app.position) ?: app.position else null
        val old = items[key]?.let { File(folder, it.file) }
        var next = items - key
        if (edit != null) {
            // a name of its own for every edit, so that the player sees that it is another file
            val name = MessageDigest.getInstance("SHA-1").digest(key.toByteArray()).joinToString("") { "%02x".format(it) } + "-${System.currentTimeMillis()}.wav"
            check(half(made).renameTo(File(folder, name)))
            next = next + (key to Kept(EditSync.Mine(link, edit, changed), name))
        }
        write(next)
        sum()
        app.editChanged(at)
        old?.delete()
    }
    private fun write(next: Map<String, Kept>) {
        val text = File(folder, "index.half")
        text.writeText(JsonObject(next.mapValues { (_, one) -> buildJsonObject { put("edit", one.edit.text); put("file", one.file); put("link", one.mine.link); one.mine.changed?.let { put("changed", it) } } }).toString())
        check(text.renameTo(index))
        items = next
    }

    // ---- the account ----

    private var gone: Map<String, EditSync.Gone>
        get() = runCatching { Json.parseToJsonElement(app.store["app.editsGone"] ?: "{}").jsonObject.mapValues { (_, one) -> EditSync.Gone(one.jsonObject.text("link"), one.jsonObject.getValue("changed").jsonPrimitive.long) } }.getOrDefault(emptyMap())
        set(all) { app.store["app.editsGone"] = if (all.isEmpty()) null else JsonObject(all.mapValues { (_, one) -> buildJsonObject { put("link", one.link); put("changed", one.changed) } }).toString() }
    private var wanted = emptyList<EditSync.Theirs>()
    private val failed = HashSet<String>()
    private var syncing = false
    private var again = false
    /** The edit from another device whose sound is being made. */
    var making by mutableStateOf<EditSync.Theirs?>(null); private set

    suspend fun sync() {
        if (syncing) { again = true; return }
        syncing = true
        try { do { again = false; syncNow() } while (again) } finally { syncing = false }
        make()
    }
    private suspend fun syncNow() {
        val who = app.account() ?: run { wanted = emptyList(); return }
        val first = app.store["app.editsAccount"] != who // all of this device's edits are new to this account
        if (first) gone = emptyMap()
        val mine = items
        val left = gone
        val reply = app.site.send("/api/me/edits", buildJsonObject { put("edits", EditSync.outgoing(mine.mapValues { it.value.mine }, left, first, System.currentTimeMillis())) })
        val theirs = (if (reply.ok) EditSync.answer(reply.json) else null) ?: return
        if (app.account() != who) return
        app.store["app.editsAccount"] = who
        // what was changed here since then, or not taken by the site, is sent next time
        val taken = theirs.mapTo(HashSet()) { it.key }
        runCatching { write(items.mapValues { (key, one) -> if (key in taken && one.mine.link.isNotEmpty() && mine[key]?.file == one.file) Kept(one.mine.copy(changed = 0), one.file) else one }) }
        gone = gone.filter { (key, one) -> key !in taken || left[key] != one }
        wanted = theirs
    }
    /** A page only works while the app is on screen: behind a locked screen nothing is made, and a sound that was being made starts over afterwards. */
    private var inFront = false
    fun cameBack() { inFront = true; failed.clear(); app.scope.launch { sync() } }
    fun wentAway() { inFront = false; making = null }
    /** One at a time, and never the song that is on: it goes on as it started. */
    fun make() {
        while (inFront && making == null) {
            val lost = gone
            val one = wanted.firstOrNull { it.key !in failed && it.key != app.current?.key && EditSync.isNew(it, items[it.key]?.mine, lost[it.key]) } ?: return
            if (one.edit != null) {
                val job = EditSync.Theirs(one.key, one.link, one.edit) // its own, so that what an earlier page or its clock still says isn't taken for this one's
                making = job
                app.scope.launch { delay(240_000); made(job, null) } // a page that never answers
            } else if (runCatching { put(one.key, one.link, null, 0, true) }.isFailure) failed += one.key
        }
    }
    /** The sound of [one] came in; without an edit it could not be made. */
    fun made(one: EditSync.Theirs, edit: SongEdit?) {
        if (making !== one) return
        if (edit == null) failed += one.key
        // it may have started, or been changed here, in the meantime
        else if (one.key != app.current?.key && EditSync.isNew(one, items[one.key]?.mine, gone[one.key]) && runCatching { put(one.key, one.link, edit, 0, true) }.isFailure) failed += one.key
        half(true).delete()
        making = null
        make()
    }
    /** What failed without a connection is tried again. */
    fun tryAgain() { failed.clear(); app.scope.launch { sync() } }
    /** Edits from before this didn't say which file they are of. The song does. */
    fun learn(songs: List<Song>) {
        val lost = items.filterValues { it.mine.link.isEmpty() }
        if (lost.isEmpty()) return
        val found = songs.filter { it.key in lost && it.link.startsWith("/") }.associate { it.key to lost.getValue(it.key).let { one -> Kept(one.mine.copy(link = it.link), one.file) } }
        if (found.isNotEmpty() && runCatching { write(items + found) }.isSuccess) app.scope.launch { sync() }
    }
}

/** What the editor asks of the app: it gives the finished sound in pieces, then the parts. */
private class FromEditor(private val view: WebView, private val song: Song?, private val making: EditSync.Theirs?, private val close: () -> Unit) {
    private fun whole(half: File) = check(half.inputStream().use { it.readNBytesOf(44) }.let { head -> head.size == 44 && (0..3).sumOf { (head[40 + it].toLong() and 255) shl (8 * it) } + 44 == half.length() })
    @JavascriptInterface fun send(text: String) {
        val said = runCatching { Json.parseToJsonElement(text).jsonObject }.getOrNull() ?: return
        val half = model.edits.half(making != null)
        if (making != null && model.edits.making !== making) return // an earlier page, which is going away
        when (said.text("does")) {
            "close" -> view.post(close)
            "failed" -> view.post { making?.let { model.edits.made(it, null) } }
            "look" -> view.post { model.store["trackerEditorLook"] = said.text("data") }
            "begin" -> half.delete()
            // a piece that doesn't fit is noticed when the sound is kept: its length is wrong then
            "piece" -> runCatching { half.appendBytes(Base64.decode(said.text("data"), Base64.DEFAULT)) }
            "save" -> view.post {
                if (making != null) return@post model.edits.made(making, runCatching { whole(half); SongEdit.of(said.text("data")) }.getOrNull())
                val song = song ?: return@post
                val whole = runCatching { Json.parseToJsonElement(said.text("data")).jsonObject["parts"] is JsonNull }.getOrDefault(false)
                val done = runCatching {
                    val edit = if (whole) null else checkNotNull(SongEdit.of(said.text("data")))
                    if (edit != null) whole(half)
                    model.edits.keep(song, edit)
                }.isSuccess
                if (!done) half.delete()
                view.evaluateJavascript("saved($done)", null)
                if (done) model.say(if (whole) "The whole song plays again" else if (model.username == null) "Edited. It plays like this on this phone" else "Edited. It plays like this on all your devices")
            }
        }
    }
    private fun java.io.InputStream.readNBytesOf(count: Int) = ByteArray(count).let { room -> val got = read(room); if (got == count) room else ByteArray(0) }
}

/** The site's song editor (editor.js), which is inside the app, so it opens without a connection. */
@Composable fun EditorScreen(song: Song, close: () -> Unit) {
    var page by remember { mutableStateOf<WebView?>(null) }
    DisposableEffect(Unit) {
        val resume = model.playing
        if (resume) model.playPause()
        onDispose { if (resume && !model.playing) model.playPause() }
    }
    // asks first when something would be lost
    BackHandler { page?.evaluateJavascript("editor ? (editor.close(), true) : false") { if (it != "true") close() } ?: close() }
    Box(Modifier.fillMaxSize().background(Color(0xFF101113)).safeDrawingPadding().testTag("editor")) {
        EditorPage(song.key, song.link, song, null, close, Modifier.fillMaxSize()) { page = it }
    }
}
/** Makes the sound of an edit from another device. It is in the window, though nobody sees it: outside of one a page can be put to sleep. */
@Composable fun EditMaker() {
    val one = model.edits.making ?: return
    key(one) { EditorPage(one.key, one.link, null, one, {}, Modifier.size(1.dp).alpha(0.02f).clearAndSetSemantics {}) {} }
}
@SuppressLint("SetJavaScriptEnabled", "JavascriptInterface")
@Composable private fun EditorPage(key: String, link: String, song: Song?, making: EditSync.Theirs?, close: () -> Unit, place: Modifier, shown: (WebView?) -> Unit) {
        AndroidView({ context ->
            WebView(context).apply {
                shown(this)
                layoutParams = ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
                setBackgroundColor(0xFF101113.toInt())
                settings.javaScriptEnabled = true
                settings.allowFileAccess = false
                settings.mediaPlaybackRequiresUserGesture = false
                addJavascriptInterface(FromEditor(this, song, making, close), "TrackerApp")
                webViewClient = object : WebViewClient() {
                    /** Without this Android ends the whole app, music too, when the pages' process dies, as on a phone short of memory. */
                    override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean { view.post { if (making != null) model.edits.made(making, null) else close() }; return true }
                    override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = true
                    override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse = when (request.url.toString()) {
                        ADDRESS -> WebResourceResponse("text/html", "utf-8", view.context.assets.open("editor.html"))
                        ADDRESS + "song" -> runCatching {
                            val here = model.downloads.file(key)
                            WebResourceResponse("application/octet-stream", null, here?.inputStream() ?: run {
                                val reply = model.site.http.newCall(Request.Builder().url(Site.address(link)).build()).execute()
                                if (!reply.isSuccessful) { reply.close(); error("the server answered ${reply.code}") }
                                reply.body.byteStream()
                            })
                        }.getOrElse { nothing() }
                        else -> nothing()
                    }
                    private fun nothing() = WebResourceResponse("text/plain", "utf-8", 404, "Not found", emptyMap(), ByteArray(0).inputStream())
                    override fun onPageFinished(view: WebView, url: String) {
                        if (song == null) return view.evaluateJavascript("makeEdit(${making?.edit?.let { Json.parseToJsonElement(it.text).jsonObject["parts"] }})", null)
                        val given = buildJsonObject {
                            put("title", songHeading(song, model.titles)); put("look", model.store["trackerEditorLook"] ?: "lab")
                            put("parts", model.edits.of(song)?.let { Json.parseToJsonElement(it.text).jsonObject["parts"] } ?: JsonNull)
                        }
                        view.evaluateJavascript("editor ? true : openEditor($given)", null)
                    }
                }
                loadUrl(ADDRESS)
            }
        }, place, onRelease = { shown(null); it.destroy() })
}
private const val ADDRESS = "https://editor.trackerplayer.invalid/"
