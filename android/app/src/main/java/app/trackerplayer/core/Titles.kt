package app.trackerplayer.core

// Spaces as a browser counts them. Java's own \s only knows the plain ones.
private const val S = "[\\s\\u00a0\\ufeff\\u1680\\u2000-\\u200a\\u2028\\u2029\\u202f\\u205f\\u3000]"
val SPACES = Regex("$S+")

class TitlePart(val id: String, val label: String, val note: String, val on: Boolean)
val TITLE_PARTS = listOf(
    TitlePart("feat", "Features", "(feat. Artist)", true),
    TitlePart("with", "With", "(with Artist)", true),
    TitlePart("version", "Version number", "[V2]", true),
    TitlePart("tag", "Other tags", "[Clean], [Demo]", true),
    TitlePart("lead", "Artist in front", "Artist - Title, on other people's songs", true),
    TitlePart("prod", "Producers", "(prod. Producer)", false),
    TitlePart("ref", "Reference artist", "(ref. Artist)", false),
    TitlePart("alt", "Other names", "(Alternate title)", false),
    TitlePart("lists", "Use in song lists too", "Off: lists show everything the tracker says", false),
)

data class TitleRules(val on: Map<String, Boolean> = TITLE_PARTS.associate { it.id to it.on }, val hideEmoji: Boolean = false) {
    fun shown(id: String) = on[id] == true
}

private fun isSymbol(code: Int) = Character.getType(code) == Character.OTHER_SYMBOL.toInt() ||
    code in 0x2190..0x21FF || code in 0x25A0..0x25FF || code in 0x2B00..0x2BFF || code in 0xFE00..0xFE0F || code in 0xE000..0xF8FF ||
    code in 0x1F000..0x1F0FF || code in 0x1F1E6..0x1F1FF || code in 0x1F200..0x1FAFF || code in 0xE0100..0xE01EF ||
    code == 0x200D || code == 0x20E3 || code == 0x203C || code == 0x2049 || code == 0x2139 || code == 0x3030

private val KEYCAP = Regex("[0-9#*]\uFE0F?\u20E3")
private val TWO_SPACES = Regex("$S{2,}")
private val LEADING_DASH = Regex("^(?:$S|[\\-–—•|:,])+")

fun stripEmoji(text: String): String {
    val without = KEYCAP.replace(text, "").let { t -> buildString { t.codePoints().forEach { if (!isSymbol(it)) appendCodePoint(it) } } }
    return without.replace(TWO_SPACES, " ").trim().replace(LEADING_DASH, "").trim().ifEmpty { text }
}

private val CREDIT_LINE = Regex("^([(\\[℗]|feat|ft\\.|prod)", RegexOption.IGNORE_CASE)

/** The title, and the credit lines the tracker writes under it. */
fun splitSongName(song: Song): Pair<String, String> {
    val lines = song.name.split("\r\n", "\n").map { it.trim() }.filter { it.isNotEmpty() }
    var end = 1
    while (end < lines.size && !CREDIT_LINE.containsMatchIn(lines[end])) end += 1
    return lines.take(end).joinToString(" ") to lines.drop(end).joinToString("\n")
}

private fun bracketPieces(text: String): List<String> {
    val pieces = mutableListOf<String>()
    var from = 0
    var i = 0
    while (i < text.length) {
        if (text[i] == '(' || text[i] == '[') {
            var depth = 0
            var close = i
            while (close < text.length) {
                if (text[close] == '(' || text[close] == '[') depth += 1
                else if ((text[close] == ')' || text[close] == ']') && --depth == 0) break
                close += 1
            }
            if (close < text.length) { // otherwise it is never closed, so it is just text
                if (i > from) pieces += text.substring(from, i)
                pieces += text.substring(i, close + 1)
                from = close + 1
                i = close
            }
        }
        i += 1
    }
    if (from < text.length) pieces += text.substring(from)
    return pieces
}

private class Piece(val id: String, val text: String)
private class Credit(val id: String, val word: String, val pattern: Regex)
private val CREDITS = listOf(
    Credit("feat", "feat.", Regex("^(?:feat(?:uring|\\.)?|ft\\.?) (.+)$", RegexOption.IGNORE_CASE)),
    Credit("with", "with", Regex("^(?:with|w/|[Cc]ollaboration with) ?(?<=[ /])(.+)$")),
    Credit("prod", "prod.", Regex("^prod(?:uced by|\\.)? (.+)$", RegexOption.IGNORE_CASE)),
    Credit("ref", "ref.", Regex("^ref\\. ?(.+)$", RegexOption.IGNORE_CASE)),
)

private fun readCredit(text: String): Piece? {
    val inner = text.replace(SPACES, " ").trim()
    return CREDITS.firstNotNullOfOrNull { credit -> credit.pattern.find(inner)?.let { Piece(credit.id, "(${credit.word} ${it.groupValues[1]})") } }
}

private val VERSION = Regex("^$S*v$S?[\\d?]", RegexOption.IGNORE_CASE)
private val BARE_CREDIT = Regex("^(.*\\S)$S+((?:feat\\.|ft\\.|prod\\.)$S*\\S.*)$", RegexOption.IGNORE_CASE)
private fun bracketed(text: String) = text.length > 1 && (text[0] == '(' || text[0] == '[') && (text.last() == ')' || text.last() == ']')

private fun titlePieces(song: Song): List<Piece> {
    val (heading, credits) = splitSongName(song)
    val parts = mutableListOf<Piece>()
    bracketPieces(heading).forEach { piece ->
        val inside = bracketed(piece)
        val inner = if (inside) piece.substring(1, piece.length - 1) else ""
        val credit = if (inside) readCredit(inner) else null
        when {
            inside && VERSION.containsMatchIn(inner) -> parts += Piece("version", piece)
            credit != null -> parts += credit
            inside && piece[0] == '[' -> parts += Piece("tag", piece)
            else -> {
                val bare = BARE_CREDIT.find(piece)?.groupValues
                parts += Piece("title", bare?.get(1) ?: piece)
                if (bare != null) parts += readCredit(bare[2]) ?: Piece("title", bare[2])
            }
        }
    }
    bracketPieces(credits).forEach { piece ->
        if (bracketed(piece)) {
            val inner = piece.substring(1, piece.length - 1)
            parts += readCredit(inner) ?: Piece("alt", "(${inner.replace(SPACES, " ").trim()})")
        } else piece.split("\n").map { it.trim() }.filter { it.isNotEmpty() }.forEach { line ->
            parts += readCredit(line.removePrefix("(").removeSuffix(")")) ?: Piece("other", line)
        }
    }
    return parts
}

private val LEAD_ARTIST = Regex("^[^(\\[]+?$S+[-–—]$S+(?=\\S)")
private val CREDIT_IDS = setOf("feat", "with", "prod", "ref", "alt")

fun shownText(text: String, rules: TitleRules) = if (rules.hideEmoji) stripEmoji(text) else text

/** For narrow places: when the title is long, its producers go on a line of their own. */
fun splitHeading(song: Song, rules: TitleRules): Pair<String, String> {
    val title = songHeading(song, rules)
    val producers = titlePieces(song).filter { it.id == "prod" }.joinToString(", ") { shownText(it.text.drop(1).dropLast(1), rules) }
    if (!rules.shown("prod") || producers.isEmpty() || title.length <= 30) return title to ""
    return songHeading(song, rules.copy(on = rules.on + ("prod" to false))) to producers
}

fun songHeading(song: Song, rules: TitleRules): String {
    var title = titlePieces(song).filter { it.id == "title" || rules.shown(it.id) }.joinToString(" ") { it.text }.replace(SPACES, " ").trim()
    if (!rules.shown("lead")) {
        var mark = 0
        while (mark < title.length) {
            val code = title.codePointAt(mark)
            if (!isSymbol(code) && !Character.isWhitespace(code)) break
            mark += Character.charCount(code)
        }
        title = title.substring(0, mark) + title.substring(mark).replace(LEAD_ARTIST, "")
    }
    return shownText(title.ifEmpty { splitSongName(song).first }, rules)
}

/** What the heading leaves out, one credit a line. */
fun songCredits(song: Song, rules: TitleRules) = titlePieces(song)
    .filter { it.id == "other" || it.id in CREDIT_IDS && !rules.shown(it.id) }
    .joinToString("\n") { shownText(it.text, rules) }

/** Two lines for lists: what the tracker says, or the short heading when that setting is on. */
fun listTitle(song: Song, rules: TitleRules): Pair<String, String> =
    if (rules.shown("lists")) songHeading(song, rules) to ""
    else splitSongName(song).let { (title, rest) -> shownText(title, rules) to shownText(rest.replace("\n", " "), rules) }

private val PRODUCER = Regex("""\((prod\.[^)]*)\)\s*$""", RegexOption.IGNORE_CASE)
/** The tags a saved file gets: the title as people set it up under Song titles, and the producer line. The server names the file after the title. */
fun fileTags(song: Song, rules: TitleRules) = songHeading(song, rules).ifEmpty { "song" } to (PRODUCER.find(stripEmoji(song.name).trim())?.groupValues?.get(1)?.trim() ?: "")
