package app.trackerplayer

import android.content.Context
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.*
import okhttp3.*
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.RequestBody.Companion.toRequestBody
import java.io.File
import java.io.IOException
import java.net.URLEncoder
import java.security.MessageDigest
import java.util.concurrent.TimeUnit

class Reply(val status: Int, val text: String) {
    val ok get() = status in 200..299
    val json: JsonObject by lazy { runCatching { Json.parseToJsonElement(text).jsonObject }.getOrDefault(JsonObject(emptyMap())) }
    val error: String get() = when {
        status == 0 -> "Can't reach the server. Check your connection."
        else -> json.text("error").ifEmpty { "Something went wrong. Try again." }
    }
}

fun JsonObject.text(key: String) = (this[key] as? JsonPrimitive)?.contentOrNull ?: ""
fun encode(text: String): String = URLEncoder.encode(text, "UTF-8")

/** Talks to the site, and keeps a copy of its lists so the app opens full even without a connection. */
class Site(context: Context) {
    private val saved = File(context.filesDir, "site").apply { mkdirs() }
    private val session = context.getSharedPreferences("session", Context.MODE_PRIVATE)
    private val home = HOME.toHttpUrl()

    /** Keeps the login between starts. It is only ever sent to the site itself. */
    private val cookies = object : CookieJar {
        override fun saveFromResponse(url: HttpUrl, cookies: List<Cookie>) {
            if (url.host != home.host) return
            cookies.firstOrNull { it.name == COOKIE }?.let {
                if (it.expiresAt <= System.currentTimeMillis() || it.value.isEmpty()) session.edit().clear().apply()
                else session.edit().putString(COOKIE, it.toString()).apply()
            }
        }
        override fun loadForRequest(url: HttpUrl): List<Cookie> {
            if (url.host != home.host || !url.isHttps && !BuildConfig.DEBUG) return emptyList()
            return listOfNotNull(session.getString(COOKIE, null)?.let { Cookie.parse(home, it) })
        }
    }
    val hasSession get() = session.contains(COOKIE)

    val http: OkHttpClient = OkHttpClient.Builder().cookieJar(cookies)
        .connectTimeout(10, TimeUnit.SECONDS).readTimeout(30, TimeUnit.SECONDS)
        .addInterceptor { it.proceed(it.request().newBuilder().header("User-Agent", "TrackerPlayer-Android/${BuildConfig.VERSION_NAME}").build()) }
        .build()

    suspend fun send(path: String, body: JsonObject? = null, method: String = if (body == null) "GET" else "POST"): Reply = withContext(Dispatchers.IO) {
        val request = Request.Builder().url(address(path)).header("X-TP", "1")
            .method(method, body?.toString()?.toRequestBody("application/json".toMediaType()) ?: if (method == "POST") ByteArray(0).toRequestBody() else null).build()
        try {
            http.newCall(request).execute().use { Reply(it.code, it.body.string()) }
        } catch (err: IOException) {
            Reply(0, "")
        }
    }

    private fun file(path: String) = File(saved, MessageDigest.getInstance("SHA-1").digest(path.toByteArray()).joinToString("") { "%02x".format(it) })

    suspend fun saved(path: String): String? = withContext(Dispatchers.IO) { file(path).takeIf { it.exists() }?.let { runCatching { it.readText() }.getOrNull() } }

    /** The newest answer, or null when it is the same as the saved one. Throws when the site can't be reached. */
    suspend fun newer(path: String, keep: (String) -> Boolean = { true }): String? = withContext(Dispatchers.IO) {
        val copy = file(path)
        val tag = File(copy.path + ".tag")
        val request = Request.Builder().url(address(path)).apply { if (copy.exists() && tag.exists()) header("If-None-Match", tag.readText()) }.build()
        http.newCall(request).execute().use { reply ->
            if (reply.code == 304) return@use null
            if (!reply.isSuccessful) throw IOException("the server answered ${reply.code}")
            val text = reply.body.string()
            if (keep(text)) {
                tag.delete() // a half-written list must not be taken for a finished one
                val fresh = File(copy.path + ".new")
                fresh.writeText(text)
                if (fresh.renameTo(copy)) reply.header("ETag")?.let(tag::writeText)
            }
            text
        }
    }

    companion object {
        const val HOME = BuildConfig.SITE
        private const val COOKIE = "tp_session"
        fun address(link: String) = if (link.startsWith("/")) HOME + link else link
    }
}
