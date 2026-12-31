package app.trackerplayer.core

import kotlinx.serialization.json.*

/** How the listener wants songs to sound. The site and the iPhone keep the same text. */
data class SoundSettings(
    val eq: Boolean = false, val bars: List<Double> = List(10) { 0.0 }, val preset: String = "Flat", val own: List<Preset> = emptyList(),
    val master: Boolean = false, val style: Int = 0, val level: Double = .5, val low: Double = .5, val mid: Double = .5, val high: Double = .5, val even: Boolean = true,
    /** What was measured of the example, and its name. */
    val other: List<Double> = emptyList(), val otherName: String = "",
) {
    data class Preset(val name: String, val bars: List<Double>)

    val text: String get() = buildJsonObject {
        fun row(list: List<Double>) = JsonArray(list.map(::JsonPrimitive))
        put("eq", eq); put("bars", row(bars)); put("preset", preset); put("own", JsonArray(own.map { buildJsonObject { put("name", it.name); put("bars", row(it.bars)) } }))
        put("master", master); put("style", style); put("level", level); put("low", low); put("mid", mid); put("high", high); put("even", even); put("other", row(other)); put("otherName", otherName)
    }.toString()

    /** In the order of master.h. */
    val numbers: FloatArray get() = (listOf(if (eq) 1.0 else 0.0) + bars + listOf(if (master) 1.0 else 0.0, style.toDouble(), level, low, mid, high, if (even) 1.0 else 0.0) + other.ifEmpty { List(8) { 0.0 } }).map { it.toFloat() }.toFloatArray()

    fun use(one: Preset) = copy(bars = one.bars, preset = one.name, eq = true)
    fun pull(bar: Int, to: Double) = copy(bars = bars.mapIndexed { i, was -> if (i == bar) Math.round(to.coerceIn(-12.0, 12.0) * 2) / 2.0 else was }, preset = "", eq = true)

    companion object {
        const val EXAMPLE = 8
        val hertz = listOf("32", "64", "125", "250", "500", "1k", "2k", "4k", "8k", "16k")
        val presets = listOf(
            Preset("Flat", listOf(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0)),
            Preset("Bass boost", listOf(6.0, 5.5, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0)),
            Preset("Deep 808s", listOf(8.0, 6.0, 2.0, -1.0, -2.0, -1.0, 0.0, 0.0, 1.0, 1.0)),
            Preset("Less bass", listOf(-7.0, -5.5, -3.5, -1.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0)),
            Preset("Vocals", listOf(-3.0, -2.5, -1.0, 0.0, 1.5, 3.0, 3.5, 2.5, 1.0, 0.0)),
            Preset("Bright", listOf(0.0, 0.0, 0.0, 0.0, 0.0, 0.5, 1.5, 3.0, 4.5, 5.5)),
            Preset("Soft highs", listOf(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.0, -2.5, -4.0, -5.5)),
            Preset("Hip-hop", listOf(5.0, 4.5, 2.0, 0.5, -1.0, -0.5, 1.0, 1.5, 2.0, 2.5)),
            Preset("Rock", listOf(4.0, 3.0, 1.5, 0.0, -1.0, -0.5, 1.0, 2.5, 3.0, 3.0)),
            Preset("Quiet listening", listOf(6.0, 4.5, 2.0, 0.0, -1.0, -0.5, 0.5, 2.0, 4.0, 4.5)),
            Preset("Small speakers", listOf(-8.0, -4.0, 3.0, 3.5, 1.5, 0.0, 1.0, 2.0, 2.0, 1.0)),
        )
        /** LabBand's styles, in the order of the engine. The last one follows an example. */
        val styles = listOf(
            "Universal" to "Full and clear, right for almost any song", "Fire" to "Heavy bass, loud and aggressive", "Clarity" to "Lighter lows, so voices and details stand out",
            "Tape" to "Warm middle and a little grit, like old tape", "Natural" to "Close to the file, only evened out", "Spatial" to "Wide, with more space left and right",
            "Cinematic" to "Smooth and roomy, the least pushed", "Punch" to "Hard drums, bright and wide", "Like a song" to "Follows the sound of a song you picked",
        )

        fun of(text: String?): SoundSettings {
            val raw = runCatching { Json.parseToJsonElement(text ?: "").jsonObject }.getOrNull() ?: return SoundSettings()
            val usual = SoundSettings()
            fun plain(key: String) = raw[key] as? JsonPrimitive
            fun on(key: String, or: Boolean) = plain(key)?.booleanOrNull ?: or
            fun number(key: String) = plain(key)?.doubleOrNull?.takeIf { it.isFinite() }?.coerceIn(0.0, 1.0) ?: .5
            fun word(from: JsonObject, key: String) = (from[key] as? JsonPrimitive)?.takeIf { it.isString }?.content
            fun row(value: JsonElement?, size: Int) = (value as? JsonArray)?.mapNotNull { (it as? JsonPrimitive)?.doubleOrNull?.takeIf(Double::isFinite) }?.takeIf { it.size == size }
            fun tame(row: List<Double>) = row.map { it.coerceIn(-12.0, 12.0) }
            val other = row(raw["other"], 8) ?: emptyList()
            return SoundSettings(on("eq", usual.eq), row(raw["bars"], 10)?.let(::tame) ?: usual.bars, word(raw, "preset") ?: usual.preset,
                (raw["own"] as? JsonArray).orEmpty().mapNotNull { it as? JsonObject }.mapNotNull { one -> row(one["bars"], 10)?.let { Preset(word(one, "name") ?: "", tame(it)) } },
                on("master", usual.master), (plain("style")?.intOrNull ?: 0).coerceIn(0, EXAMPLE).let { if (it == EXAMPLE && other.isEmpty()) 0 else it },
                number("level"), number("low"), number("mid"), number("high"), on("even", usual.even), other, word(raw, "otherName") ?: "")
        }
        /** Whether an earlier play is worth trusting: a beginning alone says too little about a song. */
        fun enough(heard: Double, seconds: Double) = heard >= 90 || seconds > 0 && heard >= seconds * .6 && heard >= 5
    }
}

/** What a file is, by how it begins. Null when it is no sound, such as an error page. */
fun audioKind(start: ByteArray): String? {
    fun at(i: Int) = if (i < start.size) start[i].toInt() and 0xFF else -1
    fun has(text: String, from: Int = 0) = text.indices.all { at(from + it) == text[it].code }
    return when {
        has("OggS") -> "ogg"
        has("RIFF") -> "wav"
        has("fLaC") -> "flac"
        has("ftyp", 4) -> "m4a"
        has("FORM") -> "aiff"
        at(0) == 0x1A && at(1) == 0x45 && at(2) == 0xDF && at(3) == 0xA3 -> "webm"
        has("ID3") -> "mp3"
        at(0) == 0xFF && at(1) and 0xF6 == 0xF0 -> "aac"
        at(0) == 0xFF && at(1) and 0xE0 == 0xE0 && at(1) >= 0 -> "mp3"
        else -> null
    }
}
