package app.trackerplayer.core

import kotlinx.serialization.json.*

/** Reads the site's lyrics answers. */
object LyricFiles {
    fun ears(times: JsonObject?): List<List<Heard>>? = (times?.get("ears") as? JsonArray)?.map { ear ->
        ear.jsonArray.map { word -> word.jsonArray.let { Heard(it[0].jsonPrimitive.content, it[1].jsonPrimitive.double.toInt(), it[2].jsonPrimitive.double.toInt()) } }
    }

    fun time(lyrics: JsonObject, seconds: Double, times: JsonObject?): TimedLyrics {
        val synced = (lyrics["synced"] as? JsonArray).orEmpty().mapNotNull { it as? JsonObject }.mapNotNull {
            LrcVersion(it["duration"]?.jsonPrimitive?.doubleOrNull ?: return@mapNotNull null, it["lrc"]?.jsonPrimitive?.contentOrNull ?: return@mapNotNull null)
        }
        val ears = ears(times)
        val words = (times?.get("words") as? JsonArray)?.map { row -> row.jsonArray.map { it.jsonPrimitive.double.toInt() } }
        val at = (times?.get("at") as? JsonArray)?.map { it.jsonPrimitive.double }
        return timeLyrics(lyrics["lyrics"]?.jsonPrimitive?.contentOrNull ?: "", synced, seconds, ears, words, at)
    }
}
