package app.trackerplayer.core

import kotlinx.serialization.json.*

/** What someone made of a song: the parts that stay, in the order they play, in seconds of the file. The site's editor.js counts the same way. [text] opens the editor again. */
class SongEdit private constructor(val parts: List<Part>, val length: Double, val text: String, private val numbers: List<Double>) {
    /** Whether everything that decides the sound is the same: a, b, fade in, fade out, gap and track of every part. */
    fun soundsLike(other: SongEdit) = numbers.size == other.numbers.size && numbers.indices.all { kotlin.math.abs(numbers[it] - other.numbers[it]) < 1e-6 }

    /** [gap] is the silence before the part, in seconds. Below zero it starts while the one before it still plays. */
    data class Part(val a: Double, val b: Double, val gap: Double = 0.0)

    /** How long the edited song plays: where the last part ends, on either track. */
    val plays: Double get() {
        var at = 0.0
        return parts.maxOf { at += it.gap + it.b - it.a; at }
    }

    /** Where a moment of the edited song is in the file. */
    fun toFile(at: Double): Double {
        var left = at
        for (part in parts) {
            left -= part.gap
            if (left < part.b - part.a) return part.a + maxOf(left, 0.0)
            left -= part.b - part.a
        }
        return parts.last().b
    }

    /** Where a moment of the file is in the edited song. A moment that was cut is where the song goes on after it. */
    fun fromFile(at: Double): Double {
        var before = 0.0
        var next: Double? = null
        for (part in parts) {
            before += part.gap
            if (at >= part.a && at < part.b) return before + at - part.a
            if (next == null && at < part.a) next = before
            before += part.b - part.a
        }
        return next ?: before
    }

    companion object {
        fun of(text: String): SongEdit? = runCatching {
            val raw = Json.parseToJsonElement(text).jsonObject
            val parts = raw.getValue("parts").jsonArray.map { Part(it.jsonObject.getValue("a").jsonPrimitive.double, it.jsonObject.getValue("b").jsonPrimitive.double, it.jsonObject["gap"]?.jsonPrimitive?.doubleOrNull ?: 0.0) }
            if (parts.isEmpty() || parts.any { it.b <= it.a }) null else SongEdit(parts, raw["length"]?.jsonPrimitive?.doubleOrNull ?: 0.0, text,
                raw.getValue("parts").jsonArray.flatMap { part -> listOf("a", "b", "in", "out", "gap", "track").map { part.jsonObject[it]?.jsonPrimitive?.doubleOrNull ?: 0.0 } })
        }.getOrNull()
    }
}
