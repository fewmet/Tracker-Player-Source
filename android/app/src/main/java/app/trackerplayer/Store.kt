package app.trackerplayer

import android.content.Context
import kotlinx.serialization.json.*

/**
 * Settings and playlists under the same names, and in the same form, as the site keeps them.
 * Names the app has no use for are kept too: an account's data is saved as one piece, so leaving one out would erase it everywhere.
 */
class Store(context: Context) {
    private val prefs = context.getSharedPreferences("site", Context.MODE_PRIVATE)
    private val waiting = context.getSharedPreferences("unsent", Context.MODE_PRIVATE)
    /** The playlists as this device and the account last agreed on, to tell a deleted one from a new one. */
    private val agreed = context.getSharedPreferences("agreed", Context.MODE_PRIVATE)
    var onChange: () -> Unit = {}

    operator fun get(key: String): String? = prefs.getString(key, null)
    fun flag(key: String) = this[key] == "1"

    operator fun set(key: String, value: String?) {
        if (this[key] == value) return
        prefs.edit().putString(key, value).apply()
        if (SYNCED.matches(key)) {
            waiting.edit().putLong(key, System.nanoTime()).apply()
            onChange()
        }
    }
    operator fun set(key: String, on: Boolean) = set(key, if (on) "1" else "0")

    private fun synced() = prefs.all.filterKeys(SYNCED::matches).mapValues { it.value as String }


    /** Changes the account has not got yet, each with the moment it was made. */
    fun unsent(): Map<String, Long> = waiting.all.mapValues { it.value as Long }
    fun sent(changes: Map<String, Long>) = waiting.edit().apply { changes.forEach { (key, at) -> if (waiting.getLong(key, 0) == at) remove(key) } }.apply()
    fun forgetUnsent() = waiting.edit().clear().apply()

    /** What this device and the account should both hold. [first] login on a device keeps both sides' playlists. */
    fun combined(account: Map<String, String>, first: Boolean): Map<String, String> = combine(account, synced(), unsent().keys, first, agreed.all.mapValues { it.value as String })

    /** [seen] is what [unsent] was when [result] was worked out: anything changed since then stays as it is here. */
    fun replaceSynced(result: Map<String, String>, seen: Map<String, Long>) {
        val changedMeanwhile = unsent().filter { seen[it.key] != it.value }.keys
        prefs.edit().apply {
            synced().keys.filter { it !in result && it !in changedMeanwhile }.forEach(::remove)
            result.filter { it.key !in changedMeanwhile }.forEach { (key, value) -> putString(key, value) }
        }.apply()
        agreed.edit().clear().apply { result.filter { it.key.startsWith("trackerPlaylists") }.forEach { (key, value) -> putString(key, value) } }.apply()
    }

    companion object {
        val SYNCED = Regex("tracker(Playlists(:[a-z0-9_-]{1,64})?|HideSnippets|HidePartial|HideReleased|HideEmoji|TitleParts|ShowUnavailable|SeparateData|ArtistOrder|MixArtists|CustomArtists|HiddenArtists|DefaultArtist)")

        fun combine(account: Map<String, String>, device: Map<String, String>, unsent: Set<String>, first: Boolean, agreed: Map<String, String> = emptyMap()): Map<String, String> {
            val result = if (first) (device + account).toMutableMap() else account.toMutableMap()
            device.forEach { (key, value) ->
                val theirs = account[key]
                if (key.startsWith("trackerPlaylists")) {
                    if (theirs != null && first) result[key] = mergePlaylists(theirs, value)
                    else if (theirs != null && key in unsent) result[key] = bothChanges(value, theirs, agreed[key] ?: "[]")
                    else if (key in unsent) result[key] = value
                } else if (!first && key in unsent) result[key] = value
            }
            if (!first) unsent.filter { it !in device }.forEach(result::remove)
            return result
        }

        private fun list(text: String) = runCatching { Json.parseToJsonElement(text).jsonArray.mapNotNull { it as? JsonObject } }.getOrDefault(emptyList())

        /** This device's changes and the account's since they last agreed. A playlist changed on one side and deleted on the other is kept. */
        fun bothChanges(device: String, account: String, agreed: String): String {
            val (mine, theirs, before) = listOf(device, account, agreed).map { text -> list(text).associateBy { it.text("id") } }
            val kept = mine.mapNotNull { (id, one) ->
                when {
                    one != before[id] -> one
                    else -> theirs[id] // changed or deleted elsewhere
                }
            }
            return JsonArray(kept + theirs.filter { (id, one) -> id !in mine && one != before[id] }.values).toString()
        }

        /** All of [main], plus the playlists only [other] has. */
        fun mergePlaylists(main: String, other: String): String {
            val mine = list(main)
            val ids = mine.mapTo(HashSet()) { it.text("id") }
            val names = mine.mapTo(HashSet()) { it.text("name").lowercase() }
            return JsonArray(mine + list(other).filter { it.text("id").isNotEmpty() && it.text("id") !in ids && it.text("name").lowercase() !in names }).toString()
        }
    }
}
