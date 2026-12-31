package app.trackerplayer

import android.content.Context
import android.content.Intent
import androidx.compose.runtime.*
import app.trackerplayer.core.*
import kotlinx.coroutines.launch
import kotlinx.serialization.json.*
import java.security.MessageDigest
import java.security.SecureRandom

/** Plays sent to the listener's Last.fm, by the same rules as the site. */
class LastFm(private val context: Context, private val model: AppModel) {
    /** What Last.fm gave this app is as good as a password: it stays out of the synced settings and out of backups. */
    private val saved = context.getSharedPreferences("lastfm", Context.MODE_PRIVATE)
    var key by mutableStateOf(saved.getString("key", null) ?: ""); private set
    var auto by mutableStateOf(model.store.flag("lastfmAutoScrobble")); private set
    /** Whether the song that is on was sent already. */
    var sent by mutableStateOf(false); private set
    private var song: Song? = null
    private var since = 0L
    private var told = false
    private var notBefore = 0L

    fun changeAuto(on: Boolean) { auto = on; model.store["lastfmAutoScrobble"] = on }
    private fun keep(new: String) { key = new; saved.edit().apply { if (new.isEmpty()) remove("key") else putString("key", new) }.apply() }
    fun disconnect() { keep(""); model.say("Last.fm disconnected") }

    /** Opens the login in the browser; the answer comes back through [answered]. The secret is kept, since Android may end the app meanwhile. */
    fun connect() {
        model.scope.launch {
            val reply = model.site.send("/lastfm/status")
            if (reply.ok && (reply.json["configured"] as? JsonPrimitive)?.booleanOrNull == false) { model.say("Last.fm isn't set up on this server yet."); return@launch }
            val secret = ByteArray(32).also { SecureRandom().nextBytes(it) }.hex()
            saved.edit().putString("secret", secret).apply()
            context.openWeb(Site.address("/lastfm/login?app=" + MessageDigest.getInstance("SHA-256").digest(secret.toByteArray()).hex()))
        }
    }
    fun answered(intent: Intent?) {
        val address = intent?.data?.takeIf { it.scheme == "trackerplayer" && it.host == "lastfm" } ?: return
        val code = address.getQueryParameter("code") ?: return
        val secret = saved.getString("secret", null) ?: return
        saved.edit().remove("secret").apply()
        model.scope.launch {
            val reply = model.site.send("/lastfm/app-session", buildJsonObject { put("code", code); put("secret", secret) })
            val new = reply.json.text("key")
            if (!reply.ok || new.isEmpty()) { model.say("Couldn't connect to Last.fm. Try again."); return@launch }
            keep(new)
            model.say("Last.fm connected")
        }
    }
    private fun ByteArray.hex() = joinToString("") { "%02x".format(it) }

    fun started(new: Song) { song = new; since = System.currentTimeMillis(); told = false; sent = false; notBefore = 0 }
    /** Called every second while a song plays. */
    fun tick(at: Double, length: Double) {
        val song = song ?: return
        if (!auto || key.isEmpty()) return
        val now = System.currentTimeMillis()
        if (!told && now - since >= 25_000) { told = true; model.scope.launch { post("now-playing", facts(song)) } }
        if (!sent && now >= notBefore && at >= scrobbleAt(length)) scrobble()
    }
    fun scrobble() {
        val song = song ?: return model.say("Play a song first")
        if (sent) return model.say("Already scrobbled")
        sent = true
        val manual = !auto
        if (manual) model.say("Scrobbling…")
        val length = trackSeconds(song.length)
        val body = facts(song) + mapOf("album" to JsonPrimitive("${model.artistOf(song)} Tracker: ${song.era.ifEmpty { "Unknown Era" }}"), "timestamp" to JsonPrimitive(System.currentTimeMillis() / 1000 - 120)) + if (length > 0) mapOf("duration" to JsonPrimitive(length)) else emptyMap()
        model.scope.launch {
            val reply = post("scrobble", body)
            val ignored = reply.json.text("ignored")
            if (reply.ok && (ignored.isEmpty() || ignored == "0")) { if (manual) model.say("Scrobbled ${songHeading(song, model.titles)}"); return@launch }
            if (reply.ok) model.say("Last.fm: ${reply.json.text("ignoredMessage").ifEmpty { "it ignored this song" }}")
            // once more a little later, unless Last.fm does not want the song at all
            if (this@LastFm.song === song && (manual || !reply.ok)) { sent = false; notBefore = System.currentTimeMillis() + 60_000 }
        }
    }
    private fun facts(song: Song): Map<String, JsonElement> = mapOf("artist" to JsonPrimitive(model.artistOf(song)), "track" to JsonPrimitive(song.name.ifEmpty { "Unknown Track" }), "era" to JsonPrimitive(song.era.ifEmpty { "Unknown Era" }))
    private suspend fun post(what: String, body: Map<String, JsonElement>): Reply {
        val used = key
        val reply = model.site.send("/lastfm/$what", JsonObject(body + ("lastfmSessionKey" to JsonPrimitive(used))))
        if (reply.status in listOf(400, 401, 403) && key == used) { keep(""); model.say("Last.fm ended the connection. Connect it again in Settings.") }
        else if (!reply.ok) model.say("Couldn't reach Last.fm.")
        return reply
    }
}
