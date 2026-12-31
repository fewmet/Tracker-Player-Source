package app.trackerplayer.core

import kotlinx.serialization.json.*
import kotlin.math.max

// How a design follows an account: the same rules as "follow the account" in the site's customize.js.

private fun JsonObject.word(key: String) = (get(key) as? JsonPrimitive)?.takeIf { it.isString }?.content
private fun JsonObject.long(key: String) = (get(key) as? JsonPrimitive)?.takeIf { !it.isString }?.doubleOrNull?.toLong()
private fun JsonObject.on(key: String) = (get(key) as? JsonPrimitive)?.takeIf { !it.isString }?.booleanOrNull

/** What this device knows of the account's design. Saved together with the design itself. */
data class DesignSync(
    /** Whose account this device last matched, and which of its saved designs it has. */
    val user: String = "", val rev: Long = 0,
    /** When something was changed here that the account doesn't have yet (in milliseconds), or 0. */
    val changed: Long = 0,
    /** The saved themes both had, to tell a deleted one from a new one. */
    val mine: List<String> = emptyList(),
) {
    /** After the account took [state], sent when this was [at]. What was changed here since then still has to go. */
    fun sent(state: DesignState, at: DesignSync, rev: Long) = copy(rev = rev, changed = if (changed == at.changed) 0 else changed, mine = state.mine.map { it.look.id })
    fun toJson() = buildJsonObject { put("user", user); put("rev", rev); put("changed", changed); put("mine", JsonArray(mine.map(::JsonPrimitive))) }
    companion object {
        fun read(raw: JsonElement?) = (raw as? JsonObject)?.let { DesignSync(it.word("user").orEmpty(), it.long("rev") ?: 0, it.long("changed") ?: 0, (it["mine"] as? JsonArray).orEmpty().mapNotNull { id -> (id as? JsonPrimitive)?.contentOrNull }) } ?: DesignSync()
    }
}
/** The lyrics settings that travel with a design. One that the account doesn't say stays as it is here. */
data class DesignLyrics(val cover: Boolean?, val size: String?, val shimmer: Boolean?, val sparks: Boolean?) {
    fun toJson() = buildJsonObject { put("cover", cover ?: true); put("size", size ?: "medium"); put("shimmer", shimmer ?: true); put("sparks", sparks ?: true) }
    companion object { fun read(raw: JsonObject) = DesignLyrics(raw.on("cover"), raw.word("size")?.let { if (it in listOf("small", "medium", "large")) it else "medium" }, raw.on("shimmer"), raw.on("sparks")) }
}
/** What the account answered. [rev] 0 means that it has no design yet; [design] is null when this device already has that one. */
class DesignReply(val rev: Long, val age: Long, val design: DesignState?, val lyrics: DesignLyrics?) {
    companion object {
        fun read(raw: JsonObject): DesignReply? {
            val found = raw["design"] as? JsonObject
            return DesignReply(raw.long("rev") ?: return null, raw.long("age") ?: 0, found?.let(Design.shared::clean), (found?.get("lyrics") as? JsonObject)?.let(DesignLyrics::read))
        }
    }
}
class DesignMeeting(val state: DesignState, val sync: DesignSync, val lyrics: DesignLyrics?, val send: Boolean)

const val DESIGN_LIMIT = 6 * 1024 * 1024 // the server's limit too
fun tooBig(size: Int) = "Your design is ${"%.1f".format(java.util.Locale.ROOT, size / 1048576.0)} MB, and an account holds ${DESIGN_LIMIT / 1048576} MB. It stays on this device only until you remove a picture or a saved theme."
/** A design as it is kept on this device, with what is known of the account's in the same file. */
fun designFile(state: DesignState, sync: DesignSync) = JsonObject(state.toJson() + ("sync" to sync.toJson()))
fun uploaded(state: DesignState, lyrics: DesignLyrics) = JsonObject(state.toJson() + ("lyrics" to lyrics.toJson()))
fun uploadOf(design: JsonObject, sync: DesignSync, now: Long) = buildJsonObject { put("design", design); put("rev", sync.rev); put("age", max(now - sync.changed, 0)) }

// the id and name of a theme don't change how it looks
private fun DesignSet.plain() = copy(look = look.copy(id = "", name = ""))

private fun together(win: DesignState, lose: DesignState, shared: List<String>, now: Long): DesignState {
    val a = win.mine.map { it.look.id }.toSet()
    val b = lose.mine.map { it.look.id }.toSet()
    // a theme both had and one side lacks now was deleted there
    val mine = (win.mine + lose.mine.filter { it.look.id !in a }).filter { val id = it.look.id; id !in shared || (id in a && id in b) }
    val known = listOf(win.set, DesignSet()) + Design.shared.themes.map { DesignSet(it) } + mine
    val lost = lose.set.plain()
    return win.copy(mine = if (known.any { it.plain() == lost }) mine else mine + lose.set.copy(look = lose.set.look.copy(id = "mine-$now", name = "Before syncing")))
}

/**
 * The newest change wins, and a design that loses is added to the saved themes. On a device's first login the account's wins,
 * unless that is still the normal look and this device has a design.
 */
fun meet(state: DesignState, sync: DesignSync, user: String, hasLyrics: Boolean, reply: DesignReply, now: Long): DesignMeeting {
    val known = sync.user == user
    val theirs = reply.design
    if (theirs == null) {
        val send = if (known) sync.changed != 0L else reply.rev == 0L && (state != DesignState() || hasLyrics)
        return DesignMeeting(state, DesignSync(user, reply.rev, if (known) sync.changed else if (send) now else 0, if (known) sync.mine else emptyList()), null, send)
    }
    val empty = DesignSet().plain()
    val first = !known && theirs.set.plain() == empty && state.set.plain() != empty
    val newer = first || (known && sync.changed != 0L && now - sync.changed < reply.age)
    val mixed = if (known && sync.changed == 0L) theirs else together(if (newer) state else theirs, if (newer) theirs else state, if (known) sync.mine else emptyList(), now)
    val send = newer || mixed != theirs
    val changed = if (!send) 0 else if (!newer) now - reply.age else if (sync.changed != 0L) sync.changed else now
    return DesignMeeting(mixed, DesignSync(user, reply.rev, changed, theirs.mine.map { it.look.id }), if (newer && !(first && !hasLyrics)) null else reply.lyrics, send)
}
