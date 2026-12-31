package app.trackerplayer

import android.content.ContentValues
import android.content.Context
import android.os.Environment
import android.provider.MediaStore
import android.webkit.MimeTypeMap
import app.trackerplayer.core.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.Request
import java.io.IOException
import java.net.URLDecoder

/** Saves the untouched file, with title, artist and cover written in, to the phone's Downloads. */
suspend fun saveSong(context: Context, song: Song): String = withContext(Dispatchers.IO) {
    val (title, comment) = fileTags(song, model.titles)
    val cover = model.coverFor(song.era, song)
    val tags = listOf("download" to "1", "t" to title, "ar" to model.artistOf(song), "al" to song.era, "y" to (if (song.eraYear > 0) "${song.eraYear}" else ""),
        "c" to comment, "g" to "Hip-Hop/Rap", "cov" to if (cover.isEmpty()) "" else Site.address(cover)).filter { it.second.isNotEmpty() }.joinToString("&") { "${it.first}=${encode(it.second)}" }
    if (!song.link.startsWith("/")) return@withContext "There is no file to save for this song."
    val address = Site.address(song.link) + (if ("?" in song.link) "&" else "?") + tags
    val files = context.contentResolver
    var entry: android.net.Uri? = null
    try {
        model.site.http.newCall(Request.Builder().url(address).build()).execute().use { reply ->
            if (!reply.isSuccessful) return@withContext "Couldn't save that song: the server answered ${reply.code}."
            val given = reply.header("Content-Disposition")?.let { Regex("""filename\*=UTF-8''([^;]+)""", RegexOption.IGNORE_CASE).find(it) }?.let { URLDecoder.decode(it.groupValues[1].replace("+", "%2B"), "UTF-8") }
            val fileName = given ?: title + when (reply.header("X-Audio-Kind")) { "mp3" -> ".mp3"; else -> ".ogg" }
            entry = files.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, ContentValues().apply {
                put(MediaStore.Downloads.DISPLAY_NAME, fileName.replace('/', ' '))
                // by the ending, not by what the host says: Android adds a second ending when the two differ
                put(MediaStore.Downloads.MIME_TYPE, MimeTypeMap.getSingleton().getMimeTypeFromExtension(fileName.substringAfterLast('.', "").lowercase()) ?: "application/octet-stream")
                put(MediaStore.Downloads.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS + "/Tracker Player")
                put(MediaStore.Downloads.IS_PENDING, 1)
            }) ?: throw IOException("no space")
            files.openOutputStream(entry!!)!!.use { reply.body.byteStream().copyTo(it) }
        }
        files.update(entry!!, ContentValues().apply { put(MediaStore.Downloads.IS_PENDING, 0) }, null, null)
        "Saved $title to Downloads"
    } catch (err: IOException) {
        entry?.let { files.delete(it, null, null) }
        "Couldn't save that song. Check your connection and free space."
    }
}
