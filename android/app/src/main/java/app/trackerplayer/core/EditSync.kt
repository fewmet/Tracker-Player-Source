package app.trackerplayer.core

import kotlinx.serialization.json.*

/** Edited songs follow an account: only the parts, never the sound. Every device cuts its own. The same rules as the site's edits.js. */
object EditSync {
    /** [changed] is when it was made here, in thousandths of a second; 0 once the account has it, and null for one from before edits followed an account. */
    data class Mine(val link: String, val edit: SongEdit, val changed: Long?)
    data class Gone(val link: String, val changed: Long)
    /** What the account holds for a song. Without an edit the whole song plays again. */
    class Theirs(val key: String, val link: String, val edit: SongEdit?)

    /** What this device has to tell. On the [first] meeting with an account that is everything. */
    fun outgoing(mine: Map<String, Mine>, gone: Map<String, Gone>, first: Boolean, now: Long) = JsonArray(
        mine.filter { (_, one) -> one.link.isNotEmpty() && (first || one.changed != 0L) }.map { (key, one) -> buildJsonObject {
            put("key", key); put("link", one.link); put("length", one.edit.length)
            put("parts", Json.parseToJsonElement(one.edit.text).jsonObject.getValue("parts"))
            put("age", if ((one.changed ?: 0) > 0) JsonPrimitive(maxOf(now - one.changed!!, 0)) else JsonNull)
        } } + gone.map { (key, one) -> buildJsonObject { put("key", key); put("link", one.link); put("parts", JsonNull); put("age", maxOf(now - one.changed, 0)) } })

    /** Null when this is not the answer: then nothing counts as sent. */
    fun answer(json: JsonObject): List<Theirs>? = (json["edits"] as? JsonArray)?.mapNotNull { raw ->
        val one = raw as? JsonObject ?: return@mapNotNull null
        fun text(name: String) = (one[name] as? JsonPrimitive)?.contentOrNull.orEmpty()
        val edit = SongEdit.of(buildJsonObject { put("parts", one["parts"] ?: JsonNull); put("length", one["length"] ?: JsonPrimitive(0)) }.toString())
        if (text("key").isEmpty() || edit == null && one["parts"] !is JsonNull) null else Theirs(text("key"), text("link"), edit)
    }

    /** Whether this still has to be done here. What was changed here and not sent yet goes first. */
    fun isNew(theirs: Theirs, mine: Mine?, gone: Gone?) = when {
        gone != null || (mine?.changed ?: 0) > 0 -> false
        theirs.edit == null -> mine != null
        else -> mine == null || !mine.edit.soundsLike(theirs.edit)
    }
}
