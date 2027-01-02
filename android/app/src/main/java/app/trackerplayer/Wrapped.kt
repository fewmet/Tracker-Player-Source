package app.trackerplayer

import android.annotation.SuppressLint
import android.content.ClipData
import android.content.ClipboardManager
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.os.Environment
import android.provider.MediaStore
import android.util.Base64
import android.view.ViewGroup
import android.webkit.*
import android.widget.Toast
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.FileProvider
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import java.io.File
import java.io.IOException

/** What the site's Wrapped (wrapped.js) asks of the app: its share sheet, its clipboard, and to close. */
private class FromPage(private val view: WebView, private val close: () -> Unit) {
    @JavascriptInterface fun send(text: String) {
        val said = runCatching { Json.parseToJsonElement(text).jsonObject }.getOrNull() ?: return
        val context = view.context
        val problem = runCatching {
            when (said.text("does")) {
                "close" -> view.post(close)
                "text" -> context.clipboard.setPrimaryClip(ClipData.newPlainText("Wrapped", said.text("data")))
                "copy", "share" -> {
                    val folder = File(context.cacheDir, "wrapped").apply { mkdirs() }
                    val file = File(folder, File(said.text("name")).name)
                    file.writeBytes(Base64.decode(said.text("data"), Base64.DEFAULT))
                    val address = FileProvider.getUriForFile(context, "${context.packageName}.files", file)
                    val clip = ClipData.newUri(context.contentResolver, file.name, address)
                    if (said.text("does") == "copy") context.clipboard.setPrimaryClip(clip)
                    else { keep(context, file, said.text("type")); view.post { context.startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType(said.text("type")).putExtra(Intent.EXTRA_STREAM, address).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION).apply { clipData = clip }, null)) } }
                }
            }
        }.exceptionOrNull()
        if (problem != null) tell("That didn't work. Check the free space on your phone.")
    }
    // the app's own messages are under this screen
    private fun tell(text: String) = view.post { Toast.makeText(view.context, text, Toast.LENGTH_LONG).show() }
    /** Puts the picture or video in the phone's gallery. */
    private fun keep(context: Context, file: File, type: String) {
        val film = type.startsWith("video")
        val files = context.contentResolver
        val entry = files.insert(if (film) MediaStore.Video.Media.EXTERNAL_CONTENT_URI else MediaStore.Images.Media.EXTERNAL_CONTENT_URI, ContentValues().apply {
            put(MediaStore.MediaColumns.DISPLAY_NAME, file.name)
            put(MediaStore.MediaColumns.MIME_TYPE, type)
            put(MediaStore.MediaColumns.RELATIVE_PATH, (if (film) Environment.DIRECTORY_MOVIES else Environment.DIRECTORY_PICTURES) + "/Tracker Player")
            put(MediaStore.MediaColumns.IS_PENDING, 1)
        }) ?: throw IOException("no space")
        try {
            files.openOutputStream(entry)!!.use { out -> file.inputStream().use { it.copyTo(out) } }
            files.update(entry, ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }, null, null)
        } catch (err: IOException) { files.delete(entry, null, null); throw err }
        tell("Saved to your gallery")
    }
    private val Context.clipboard get() = getSystemService(ClipboardManager::class.java)
}

/** The site's Wrapped over the whole app. It gets the year from the app, so the login never goes into the page. */
@SuppressLint("SetJavaScriptEnabled", "JavascriptInterface")
@Composable fun WrappedScreen(year: String, close: () -> Unit) {
    var shown by remember { mutableStateOf(false) }
    // Wrapped has music of its own; what was playing goes on afterwards
    DisposableEffect(Unit) {
        val resume = model.playing
        if (resume) model.playPause()
        onDispose { if (resume && !model.playing) model.playPause() }
    }
    fun failed() { close(); model.say("Couldn't open your Wrapped. Check your connection.") }
    Box(Modifier.fillMaxSize().background(Color(0xFF0C0C0C)).safeDrawingPadding().testTag("wrapped"), Alignment.Center) {
        AndroidView({ context ->
            WebView(context).apply {
                // without this the page is told that the screen has no height
                layoutParams = ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
                setBackgroundColor(0xFF0C0C0C.toInt())
                alpha = 0f
                settings.javaScriptEnabled = true
                settings.domStorageEnabled = true
                settings.allowFileAccess = false
                settings.mediaPlaybackRequiresUserGesture = false
                addJavascriptInterface(FromPage(this, close), "TrackerApp")
                webViewClient = object : WebViewClient() {
                    /** Without this Android ends the whole app, music too, when the pages' process dies, as on a phone short of memory. */
                    override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean { view.post { close() }; return true }
                    override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = request.isForMainFrame && !request.url.toString().startsWith(Site.HOME + "/")
                    override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) { if (request.isForMainFrame) failed() }
                    override fun onReceivedHttpError(view: WebView, request: WebResourceRequest, reply: WebResourceResponse) { if (request.isForMainFrame) failed() }
                    override fun onPageFinished(view: WebView, url: String) {
                        if (shown) return
                        view.evaluateJavascript("typeof openWrapped === 'function' && (openWrapped($year), true)") { if (it == "true") { shown = true; view.alpha = 1f } else failed() }
                    }
                }
                loadUrl(Site.HOME + "/?wrapped")
            }
        }, Modifier.fillMaxSize(), onRelease = { it.destroy() })
        if (!shown) {
            Text("Adding up your year", color = Color(0xFFF7F5F0), style = type(16))
            RoundBtn(R.drawable.i_close, "Close", Modifier.align(Alignment.TopEnd).padding(14.dp), size = 48.dp, drawing = 20.dp, tint = Color(0xFFF7F5F0)) { close() }
        }
    }
}
