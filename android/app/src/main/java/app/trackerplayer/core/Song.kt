package app.trackerplayer.core

import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.intOrNull
import java.text.Normalizer

/** One row of a tracker. [raw] is the row exactly as the site sent it, so saved playlists lose nothing. */
class Song(val raw: JsonObject) {
    private fun text(key: String) = (raw[key] as? JsonPrimitive)?.contentOrNull ?: ""
    val name = text("name")
    val era = text("era")
    val artist = text("artist")
    val artistName = text("artistName")
    val section = text("section")
    val date = text("date")
    val notes = text("notes")
    val length = text("length")
    val type = text("type")
    val quality = text("quality")
    val availableLength = text("availableLength")
    val link = text("link")
    val originalLink = text("originalLink")
    val trackerCellLink = text("trackerCellLink")
    val cover = text("cover")
    val pillowsId = text("pillowsId")
    /** A leaked version of a song that has come out. */
    val isOut = (raw["isOut"] as? JsonPrimitive)?.booleanOrNull == true
    val streamingOnly = (raw["streamingOnly"] as? JsonPrimitive)?.booleanOrNull == true
    val onAlbum = (raw["onAlbum"] as? JsonPrimitive)?.booleanOrNull == true
    val eraYear = (raw["eraYear"] as? JsonPrimitive)?.intOrNull ?: 0

    val key = "$artist|$section|$era|$name|${originalLink.ifEmpty { link }}"
    val portion get() = availableLength.ifEmpty { type }.trim()

    /** What search looks through, worked out once because search runs on every letter typed. */
    val searchName by lazy(LazyThreadSafetyMode.PUBLICATION) { searchText(name) }
    val searchEra by lazy(LazyThreadSafetyMode.PUBLICATION) { searchText(era) }
    val searchAll by lazy(LazyThreadSafetyMode.PUBLICATION) { "$searchName $searchEra ${searchText(notes)}" }

    /** Why there is nothing to play, or "" when there is. */
    val unavailable: String = when {
        portion.lowercase() in UNPLAYABLE -> portion
        quality.trim().lowercase() in UNPLAYABLE -> quality.trim()
        BLOCKED_HOSTS.containsMatchIn(originalLink) -> "Unplayable Link"
        streamingOnly -> "Streaming Only"
        else -> ""
    }

    override fun equals(other: Any?) = other is Song && other.key == key
    override fun hashCode() = key.hashCode()

    private companion object {
        val UNPLAYABLE = setOf("not available", "confirmed", "rumored", "conflicting sources")
        val BLOCKED_HOSTS = Regex("""(krakenfiles\.com|music\.froste\.lol)""", RegexOption.IGNORE_CASE)
    }
}

data class ShowRules(val hideSnippets: Boolean = false, val hidePartial: Boolean = false, val showUnavailable: Boolean = false, val hideReleased: Boolean = false) {
    private fun hidden(song: Song): Boolean {
        if (hideReleased && song.isOut) return true
        if (!hideSnippets && !hidePartial) return false
        val portion = song.portion.lowercase()
        return hideSnippets && "snippet" in portion || hidePartial && "partial" in portion
    }
    fun playable(song: Song) = song.unavailable.isEmpty() && !hidden(song)
    fun visible(songs: List<Song>) = songs.filter { !hidden(it) && (showUnavailable || it.unavailable.isEmpty() || it.streamingOnly) }
}

class Era(val name: String, val songs: List<Song>) {
    val year = songs.firstOrNull { it.eraYear != 0 }?.eraYear ?: 0
    private val album: Int = songs.count { it.onAlbum }
    val count: Int = if (album > 0) album else songs.size
    val more = songs.size - count
    val countText = "$count ${if (count == 1) "song" else "songs"}"
}

/** Sorting inside an era. Songs that come out equal keep the tracker's own order, and playing the era in order follows what the list shows. */
enum class EraSort(val key: String, val label: String) {
    TRACKER("tracker", "Tracker order"), LEAK("leak", "By leak type"), QUALITY("quality", "By quality"), LENGTH("length", "Longest first"), NAME("name", "A to Z");

    fun sorted(songs: List<Song>): List<Song> {
        fun rank(words: List<String>, value: String) = value.lowercase().let { low -> words.indexOfFirst { it in low } }.let { if (it < 0) words.size else it }
        val gone = { song: Song -> if (song.unavailable.isEmpty()) 0 else 1 }
        val leak = { song: Song -> rank(LEAKS, song.portion) }
        val quality = { song: Song -> rank(QUALITIES, song.quality) }
        return when (this) {
            TRACKER -> songs
            LEAK -> songs.sortedWith(compareBy(gone, leak, quality))
            QUALITY -> songs.sortedWith(compareBy(gone, quality, leak))
            LENGTH -> songs.sortedWith(compareBy(gone, { -trackSeconds(it.length) }))
            NAME -> songs.map { it to searchText(it.name) }.sortedBy { it.second }.map { it.first }
        }
    }
    companion object {
        private val LEAKS = listOf("og file", "full", "tagged", "edited", "stem", "partial", "vocals", "beat", "snippet")
        private val QUALITIES = listOf("lossless", "cd", "high", "low", "recording", "performance")
        fun of(key: String?) = entries.find { it.key == key } ?: TRACKER
    }
}

fun erasOf(visible: List<Song>): List<Era> =
    visible.filter { it.era.isNotEmpty() }.groupBy { it.era }.map { (name, songs) -> Era(name, songs) }

private val MARKS = Regex("[\u0300-\u036f]")
private val APOSTROPHES = Regex("[’']")
private val NOT_PLAIN = Regex("[^a-z0-9]+")
private fun plain(text: String) = Normalizer.normalize(text, Normalizer.Form.NFD).replace(MARKS, "").lowercase()

fun searchText(text: String) = plain(text).replace(APOSTROPHES, "").replace(NOT_PLAIN, " ").trim()
fun looseEraName(era: String) = plain(era).replace(NOT_PLAIN, "")
fun normalEraName(era: String) = plain(era).replace(SPACES, " ").trim()

fun searchSongs(query: String, songs: List<Song>): List<Song> {
    val words = searchText(query).split(" ").filter { it.isNotEmpty() }
    if (words.isEmpty()) return songs
    return songs.mapNotNull { song ->
        if (!words.all { it in song.searchAll }) return@mapNotNull null
        var score = 0
        if (words.all { it in song.searchName }) score += 10
        if (song.searchName.startsWith(words[0])) score += 4
        if (words.all { it in song.searchEra }) score += 3
        song to score
    }.sortedByDescending { it.second }.map { it.first }
}

/** "2:03" in seconds, 0 when it is not a length. */
/** When a song counts as heard, in seconds: half of it, but never before 20 seconds nor after 4 minutes. */
fun scrobbleAt(length: Double) = if (length > 0) (length / 2).coerceIn(20.0, 240.0) else 20.0

fun trackSeconds(text: String): Int {
    val parts = text.replaceFirst("+", "").trim().split(":").map { it.trim().ifEmpty { "0" }.toIntOrNull() ?: return 0 }
    return if (parts.size in 2..3) parts.fold(0) { sum, part -> sum * 60 + part } else 0
}

fun clock(seconds: Double) = if (!seconds.isFinite() || seconds < 0) "0:00" else "${seconds.toInt() / 60}:${(seconds.toInt() % 60).toString().padStart(2, '0')}"

/** Era pictures of one tracker: [found] by the site, [hand] picked by a person (which win). */
class Covers(val found: Map<String, String>, val hand: Map<String, String>) {
    private val all = found + hand
    private val byHand = hand.keys.reversed().associate { looseEraName(it) to hand.getValue(it) }
    private val normal = all.keys.reversed().associate { normalEraName(it) to all.getValue(it) }
    private val loose = all.keys.reversed().associate { looseEraName(it) to all.getValue(it) }

    fun of(era: String, song: Song?): String {
        val squeezed = looseEraName(era)
        val url = (if (squeezed.isEmpty()) null else byHand[squeezed]) ?: all[era] ?: normal[normalEraName(era)]
            ?: (if (squeezed.isEmpty()) null else loose[squeezed]) ?: song?.cover?.trim()?.takeIf { it.startsWith("http") } ?: ""
        return OLD_APPLE_ART.replace(url, "https://is1-ssl.mzstatic.com/image/thumb/$1/600x600bb.jpg")
    }

    private companion object {
        val OLD_APPLE_ART = Regex("""^https?://a\d+\.mzstatic\.com/(?:[a-z]{2}/)?r\d+/(?:\d+/)?(Music\d*/v4/.+/[^/?#]+\.(?:jpe?g|png))$""", RegexOption.IGNORE_CASE)
    }
}

private val VERSION_AT_END = Regex("""\s*\[V\d+]\s*$""", RegexOption.IGNORE_CASE)

fun movingCoverFor(covers: Map<String, String>, era: String): String {
    val wanted = looseEraName(era)
    if (wanted.isEmpty()) return ""
    val match = covers.keys.firstOrNull { looseEraName(it) == wanted } ?: covers.keys.firstOrNull { looseEraName(it.replace(VERSION_AT_END, "")) == wanted }
    return covers[match] ?: ""
}

/** The same cover, sharp enough for the player and the lyrics page. Lists keep the light one. */
fun largeCover(url: String): String = when {
    url.startsWith("/sheet-image?") -> "$url&large=1"
    url.endsWith("/600x600bb.jpg") -> url.removeSuffix("600x600bb.jpg") + "1200x1200bb.jpg"
    else -> url
}
