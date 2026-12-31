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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.viewinterop.AndroidView
import app.trackerplayer.core.*
import kotlinx.serialization.json.*
import okhttp3.Request
import java.io.File
import java.security.MessageDigest

/** Songs people edited: which parts stay, and the finished sound that plays in place of the file. The file itself stays as it is. */
class Edits(context: Context, private val app: AppModel) {
    private class Kept(val edit: SongEdit, val file: String)

    private val folder = File(context.noBackupFilesDir, "edits").apply { mkdirs() }
    private val index = File(folder, "index.json")
    private var items by mutableStateOf<Map<String, Kept>>(emptyMap())
    val count get() = items.size
    var bytes by mutableLongStateOf(0); private set

    init {
        items = runCatching { Json.parseToJsonElement(index.readText()).jsonObject }.getOrNull().orEmpty().mapNotNull { (key, raw) ->
            val one = raw as? JsonObject ?: return@mapNotNull null
            val edit = SongEdit.of(one.text("edit")) ?: return@mapNotNull null
            one.text("file").takeIf { File(folder, it).exists() }?.let { key to Kept(edit, it) }
        }.toMap()
        sum()
    }
    private fun sum() { bytes = items.values.sumOf { File(folder, it.file).length() } }

    fun of(song: Song?) = song?.let { items[it.key]?.edit }
    fun file(song: Song) = items[song.key]?.let { File(folder, it.file) }
    /** Where the editor's sound comes in. */
    val half get() = File(folder, "new.half")

    /** Keeps the edit whose sound is in [half], or takes the edit of the song away when there is none. */
    fun keep(song: Song, edit: SongEdit?) {
        val at = if (song == app.current) of(song)?.toFile(app.position) ?: app.position else null
        val old = file(song)
        var next = items - song.key
        if (edit != null) {
            // a name of its own for every edit, so that the player sees that it is another file
            val name = MessageDigest.getInstance("SHA-1").digest(song.key.toByteArray()).joinToString("") { "%02x".format(it) } + "-${System.currentTimeMillis()}.wav"
            check(half.renameTo(File(folder, name)))
            next = next + (song.key to Kept(edit, name))
        }
        val text = File(folder, "index.half")
        text.writeText(JsonObject(next.mapValues { (_, one) -> buildJsonObject { put("edit", one.edit.text); put("file", one.file) } }).toString())
        check(text.renameTo(index))
        items = next
        sum()
        app.editChanged(song, at)
        old?.delete()
    }
}

/** What the editor asks of the app: it gives the finished sound in pieces, then the parts. */
private class FromEditor(private val view: WebView, private val song: Song, private val close: () -> Unit) {
    @JavascriptInterface fun send(text: String) {
        val said = runCatching { Json.parseToJsonElement(text).jsonObject }.getOrNull() ?: return
        val half = model.edits.half
        when (said.text("does")) {
            "close" -> view.post(close)
            "look" -> view.post { model.store["trackerEditorLook"] = said.text("data") }
            "begin" -> half.delete()
            // a piece that doesn't fit is noticed when the sound is kept: its length is wrong then
            "piece" -> runCatching { half.appendBytes(Base64.decode(said.text("data"), Base64.DEFAULT)) }
            "save" -> view.post {
                val whole = runCatching { Json.parseToJsonElement(said.text("data")).jsonObject["parts"] is JsonNull }.getOrDefault(false)
                val done = runCatching {
                    val edit = if (whole) null else checkNotNull(SongEdit.of(said.text("data")))
                    if (edit != null) check(half.inputStream().use { it.readNBytesOf(44) }.let { head -> head.size == 44 && (0..3).sumOf { (head[40 + it].toLong() and 255) shl (8 * it) } + 44 == half.length() })
                    model.edits.keep(song, edit)
                }.isSuccess
                if (!done) half.delete()
                view.evaluateJavascript("saved($done)", null)
                if (done) model.say(if (whole) "The whole song plays again" else "Edited. It plays like this on this phone")
            }
        }
    }
    private fun java.io.InputStream.readNBytesOf(count: Int) = ByteArray(count).let { room -> val got = read(room); if (got == count) room else ByteArray(0) }
}

/** The site's song editor (editor.js), which is inside the app, so it opens without a connection. */
@SuppressLint("SetJavaScriptEnabled", "JavascriptInterface")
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
        AndroidView({ context ->
            WebView(context).apply {
                page = this
                layoutParams = ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
                setBackgroundColor(0xFF101113.toInt())
                settings.javaScriptEnabled = true
                settings.allowFileAccess = false
                settings.mediaPlaybackRequiresUserGesture = false
                addJavascriptInterface(FromEditor(this, song, close), "TrackerApp")
                webViewClient = object : WebViewClient() {
                    override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = true
                    override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse = when (request.url.toString()) {
                        ADDRESS -> WebResourceResponse("text/html", "utf-8", view.context.assets.open("editor.html"))
                        ADDRESS + "song" -> runCatching {
                            val here = model.downloads.file(song)
                            WebResourceResponse("application/octet-stream", null, here?.inputStream() ?: run {
                                val reply = model.site.http.newCall(Request.Builder().url(Site.address(song.link)).build()).execute()
                                if (!reply.isSuccessful) { reply.close(); error("the server answered ${reply.code}") }
                                reply.body.byteStream()
                            })
                        }.getOrElse { nothing() }
                        else -> nothing()
                    }
                    private fun nothing() = WebResourceResponse("text/plain", "utf-8", 404, "Not found", emptyMap(), ByteArray(0).inputStream())
                    override fun onPageFinished(view: WebView, url: String) {
                        val given = buildJsonObject {
                            put("title", songHeading(song, model.titles)); put("look", model.store["trackerEditorLook"] ?: "lab")
                            put("parts", model.edits.of(song)?.let { Json.parseToJsonElement(it.text).jsonObject["parts"] } ?: JsonNull)
                        }
                        view.evaluateJavascript("editor ? true : openEditor($given)", null)
                    }
                }
                loadUrl(ADDRESS)
            }
        }, Modifier.fillMaxSize(), onRelease = { page = null; it.destroy() })
    }
}
private const val ADDRESS = "https://editor.trackerplayer.invalid/"
