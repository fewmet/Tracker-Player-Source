package app.trackerplayer.core

import java.text.Normalizer
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

class LyricLine(var t: Double, val text: String)
class Adlib(val text: String, var t: Double, val after: Int?)
class LyricRow(var t: Double, val sung: Double, val main: String, val adlibs: MutableList<Adlib>) {
    var words: List<Double>? = null
    var end = 0.0
}
/** [sure] is for words of timed lyrics, where only lines have a known moment: 2 opens a line, 1 is early in a line sung at a normal pace, 0 later in one, -1 can be anywhere. */
class Heard(val word: String, val from: Int, val to: Int, val sure: Int = 0)
class LrcVersion(val duration: Double, val lrc: String)

private class SplitAdlib(val text: String, val at: Double, val after: Int)
private val BRACKET = Regex("""\([^()]*(?:\)|$)""")
private val CLOSED_BRACKET = Regex("""\([^()]*\)""")
private val SOMETHING_INSIDE = Regex("""[^()\s]""")
private val SPACE_BEFORE_MARK = Regex(""" (?=[,.!?;:])""")
private val LEADING_MARKS = Regex("""^[\s,.;:]+""")

/** Pulls the (ad-libs) out of a line. */
private fun splitAdlibs(text: String): Pair<String, List<SplitAdlib>> {
    val adlibs = mutableListOf<SplitAdlib>()
    val main = BRACKET.replace(text) { found ->
        if (SOMETHING_INSIDE.containsMatchIn(found.value)) {
            val before = CLOSED_BRACKET.replace(text.substring(0, found.range.first), " ").trim()
            adlibs += SplitAdlib(found.value, found.range.first.toDouble() / text.length, if (before.isEmpty()) 0 else before.split(SPACES).size)
        }
        " "
    }.replace(SPACES, " ").replace(SPACE_BEFORE_MARK, "").replace(LEADING_MARKS, "").trim()
    return main to adlibs
}

fun lyricRows(lines: List<LyricLine>): List<LyricRow> {
    val rows = mutableListOf<LyricRow>()
    var before: LyricRow? = null
    lines.forEachIndexed { i, line ->
        val (main, adlibs) = splitAdlibs(line.text)
        val next = lines.getOrNull(i + 1)?.t ?: Double.POSITIVE_INFINITY
        val sung = min(next - line.t, 0.3 + line.text.length * 0.065)
        val timed = adlibs.map { Adlib(it.text, line.t + it.at * sung, it.after) }
        val last = before
        if (main.isEmpty() && timed.isNotEmpty() && last != null) last.adlibs += timed.map { Adlib(it.text, it.t, null) }
        else rows += LyricRow(line.t, sung, main, timed.toMutableList())
        before = if (main.isNotEmpty()) rows.last() else null
    }
    return rows
}

private val SECTION = Regex("""^\[.*]$""")
fun lyricTextRows(text: String): List<LyricRow> {
    val lines = text.split("\n").map { it.trim() }.filter { it.isNotEmpty() && !SECTION.matches(it) }
    val rows = lyricRows(lines.mapIndexed { i, line -> LyricLine(i.toDouble(), line) })
    // an ad-lib that had a line to itself comes after every word of the line above
    rows.forEach { row -> row.adlibs.replaceAll { if (it.after == null) Adlib(it.text, it.t, Int.MAX_VALUE) else it } }
    return rows
}

private fun alike(a: String, b: String): Double {
    if (a == b) return if (a.length > 3) 2.0 else 1.3
    if (min(a.length, b.length) < 3) return -1.0
    var row = IntArray(b.length + 1) { it }
    for (i in 1..a.length) {
        val next = IntArray(b.length + 1)
        next[0] = i
        for (j in 1..b.length) next[j] = minOf(row[j] + 1, next[j - 1] + 1, row[j - 1] + if (a[i - 1] != b[j - 1]) 1 else 0)
        row = next
    }
    val same = 1 - row[b.length].toDouble() / max(a.length, b.length)
    return if (same >= 0.75) 1.0 else if (same >= 0.6) 0.4 else -1.0
}

private val DROPPED_G = Regex("in['’](?![a-z])")
private val NOT_LETTERS = Regex("[^a-z0-9]")
private fun plainWord(word: String) = Normalizer.normalize(word.lowercase(), Normalizer.Form.NFKD).replaceFirst(DROPPED_G, "ing").replace(NOT_LETTERS, "")

/** The heard word for each of the lyrics' words. [part]: only a stretch of the lyrics is sung, so what lies before and after it costs nothing. */
private fun findWords(words: List<String>, heard: List<Heard>, part: Boolean = false): MutableList<Heard?> {
    val a = words.map(::plainWord)
    val b = heard.map { plainWord(it.word) }
    val wide = b.size + 1
    val score = FloatArray((a.size + 1) * wide)
    val step = ByteArray(score.size)
    val known = HashMap<String, Double>()
    fun like(x: String, y: String) = if (x.isEmpty() || y.isEmpty()) -1.0 else known.getOrPut("$x $y") { alike(x, y) }
    for (i in 0..a.size) for (j in 0..b.size) {
        if (j == 0 && (i == 0 || part)) continue
        val at = i * wide + j
        val both = if (i > 0 && j > 0) score[at - wide - 1] + like(a[i - 1], b[j - 1]) else Double.NEGATIVE_INFINITY
        val up = if (i > 0) score[at - wide] - 0.12 else Double.NEGATIVE_INFINITY
        val left = if (j > 0) score[at - 1] - 0.12 else Double.NEGATIVE_INFINITY
        val best = maxOf(both, up, left)
        step[at] = if (both == best) 0 else if (up == best) 1 else 2
        score[at] = best.toFloat()
    }
    val found = arrayOfNulls<Heard>(a.size)
    val spot = IntArray(a.size)
    var i = a.size
    var j = b.size
    if (part) for (n in a.indices) if (score[n * wide + b.size] > score[i * wide + b.size]) i = n
    while (i > 0 && j > 0) {
        val move = step[i * wide + j].toInt()
        if (move == 0 && like(a[i - 1], b[j - 1]) > 0) { found[i - 1] = heard[j - 1]; spot[i - 1] = j }
        if (move != 2) i -= 1
        if (move != 1) j -= 1
    }
    // a word only counts when its neighbours were heard around the same time. Slowly sung words
    // are far apart in time, but still come right after each other
    return found.indices.map { at ->
        val hit = found[at] ?: return@map null
        val near = (max(at - 4, 0)..min(at + 4, found.lastIndex)).count { o ->
            val apart = abs((found[o] ?: return@count false).from - hit.from)
            val far = abs(o - at)
            o != at && (apart <= 35 + 75 * far || abs(spot[o] - spot[at]) <= far + 1 && apart <= 500 * far)
        }
        if (near >= 2) hit else null
    }.toMutableList()
}

/** The timed lyrics of the cut nearest in length, as words with a moment each, like the heard ones. */
fun timedWords(synced: List<LrcVersion>, seconds: Double): List<Heard> {
    val rows = lyricRows(parseLrc((synced.minByOrNull { abs(it.duration - seconds) } ?: return emptyList()).lrc))
    return rows.flatMapIndexed { n, row ->
        val words = if (row.main.isEmpty()) emptyList() else row.main.split(" ")
        val pace = row.sung * 100 / max(words.size, 1)
        val steady = n + 1 < rows.size && rows[n + 1].t - row.t <= row.sung * 1.5
        words.mapIndexed { i, word ->
            Heard(word, jsRound(row.t * 100 + i * pace), jsRound(row.t * 100 + (i + 1) * pace), if (i == 0) 2 else if (!steady) -1 else if (i < 3) 1 else 0)
        }
    }
}

private class Move(val both: Boolean, val by: Int?)

/** Lines nobody heard, or that were heard in the wrong place, get their moment from timed lyrics.
 *  Those may be of another cut: they are moved by as much as the lines around are apart in the two. */
private fun fillFromTimed(best: MutableList<Heard?>, words: List<String>, lineOf: List<Int>, silent: MutableList<Boolean>, timed: List<Heard>, sure: List<Boolean>) {
    val hits = findWords(words, timed)
    if (keepToLines(best, hits, lineOf, sure)) return
    // how far the timed lyrics have to move at each word, or null when that isn't clear
    fun moves(): List<Move> {
        fun near(order: IntProgression): Array<Int?> {
            val last = mutableListOf<Int>()
            val at = arrayOfNulls<Int>(words.size)
            for (i in order) {
                at[i] = if (last.size >= 2) last.sorted()[last.size / 2] else null
                val heard = best[i]
                val hit = hits[i]
                if (heard != null && hit != null && hit.sure > 0 && !silent[lineOf[i]]) { last += heard.from - hit.from; if (last.size > 3) last.removeAt(0) }
            }
            return at
        }
        val before = near(words.indices)
        val after = near(words.indices.reversed())
        return words.indices.map { i ->
            val a = before[i]
            val b = after[i]
            // another move on each side means that one of the two cuts has something extra in between
            if (a == null || b == null) Move(false, a ?: b) else Move(true, if (abs(a - b) <= 150) jsRound((a + b) / 2.0) else null)
        }
    }
    val first = moves()
    val wrong = words.indices.filter { i ->
        val by = first[i].by
        val heard = best[i]
        val hit = hits[i]
        first[i].both && by != null && heard != null && hit != null && hit.sure >= 0 && abs(heard.from - hit.from - by) > if (hit.sure > 0) 100 else 150
    }
    wrong.forEach { silent[lineOf[it]] = true }
    val move = moves()

    for (i in words.indices) if (silent[lineOf[i]]) best[i] = null
    val next = IntArray(words.size)
    var at = Int.MAX_VALUE
    for (i in words.indices.reversed()) { next[i] = at; best[i]?.let { at = it.from } }
    var done = -1
    for (i in words.indices) {
        val hit = hits[i]
        val by = move[i].by
        if (best[i] == null && hit != null && by != null && (silent[lineOf[i]] || hit.sure == 2)) {
            val from = hit.from + by
            if (from > done && from < next[i]) best[i] = Heard(hit.word, from, min(hit.to + by, next[i]))
        }
        best[i]?.let { done = it.from }
    }
}

/** When the timed lyrics run alongside the song from start to end, only moved by one amount, their lines say where a word can be.
    What was heard outside its own line was heard at the wrong moment, unless both listens heard it there (sure). */
private fun keepToLines(best: MutableList<Heard?>, hits: List<Heard?>, lineOf: List<Int>, sure: List<Boolean>): Boolean {
    val opens = lineOf.indices.filter { hits[it]?.sure == 2 && lineOf[it] != lineOf.getOrNull(it - 1) }
    val apart = opens.mapNotNull { i -> best[i]?.let { it.from - hits[i]!!.from } }
    fun beside(one: Int, list: List<Int>) = list.filter { abs(it - one) <= 20 }
    val most = apart.map { beside(it, apart) }.maxByOrNull { it.size } ?: return false
    if (most.size < 6 || most.size < apart.size * 0.4) return false
    val by = most.sorted()[most.size / 2]
    // lines in a row that agree on another amount: this is another cut, with something added or left out
    if (apart.indices.any { abs(apart[it] - by) > 40 && apart.size >= it + 5 && beside(apart[it], apart.subList(it, it + 5)).size == 5 }) return false

    val starts = HashMap<Int, Int>()
    opens.forEach { i ->
        val hit = hits[i]!!
        val at = hit.from + by
        val heard = best[i]
        if (heard == null || !sure[i] && abs(heard.from - at) > 60) best[i] = Heard(hit.word, at, hit.to + by)
        starts[lineOf[i]] = best[i]!!.from
    }
    val first = HashMap<Int, Int>()
    val end = HashMap<Int, Int>()
    lineOf.forEachIndexed { i, line -> first.putIfAbsent(line, i); end[line] = i + 1 }
    val fast = 12 // nobody sings more words than one in this time
    var done = -1
    for (i in best.indices) {
        val at = best[i]?.from ?: continue
        val line = lineOf[i]
        val from = starts[line]
        val to = starts[line + 1]
        val outside = from != null && at < from + (i - first[line]!!) * fast || to != null && at > to - (end[line]!! - i) * fast
        val opener = i == first[line] && from != null
        if (at < done || !opener && !sure[i] && outside) best[i] = null else done = at
    }
    return true
}

/** How long a word takes in this song, with the breaths between lines. In hundredths of a second. */
private fun paceOf(hits: List<Heard?>): Double {
    var time = 0
    var words = 0
    var last = -1
    hits.forEachIndexed { i, hit ->
        if (hit == null) return@forEachIndexed
        if (last >= 0 && hit.from - hits[last]!!.from <= 300 + 60 * (i - last)) { time += hit.from - hits[last]!!.from; words += i - last }
        last = i
    }
    return if (words < 20) 30.0 else (time.toDouble() / words).coerceIn(15.0, 60.0)
}

/** The listener can miss a whole verse that is sung. Words it did not hear count as missed, not as left out of the song, when there is time to sing them and hardly anything else was heard in that time. */
private fun missedThere(size: Int, from: Int, to: Int, ears: List<List<Heard>>, pace: Double) =
    size * pace * 0.8 <= to - from && ears.all { heard -> heard.count { it.from >= from && it.to <= to } < size * 0.4 }

/** A word or two heard by chance can leave the lines beside them no time at all: then those are not heard either. */
private fun dropChance(best: MutableList<Heard?>) {
    fun after(n: Int) = (n until best.size).firstOrNull { best[it] != null } ?: best.size
    fun room(a: Int, b: Int) = (best[b]!!.from - if (a < 0) 0 else best[a]!!.to).toDouble() / (b - a - 1)
    var i = 0
    while (i < best.size) {
        if (best[i] != null) { i += 1; continue }
        var from = i - 1
        var to = after(i)
        val size = to - i
        val next = to
        val chance = mutableListOf<Int>()
        while (size >= 4 && from >= 0 && to < best.size && chance.size < 8 && room(from, to) < 8) {
            val a = (from - 1 downTo 0).firstOrNull { best[it] != null } ?: -1
            val b = after(to + 1)
            if (b == best.size || room(a, to) >= room(from, b)) { chance += from; from = a } else { chance += to; to = b }
        }
        if (chance.isNotEmpty() && room(from, to) >= 8) chance.forEach { best[it] = null }
        i = max(next, to) + 1
    }
}

/** When each word of each line is sung (hundredths of a second, last one is the line's end), or null when the lyrics are not what is sung. */
fun lyricTimesByEar(lines: List<String>, ears: List<List<Heard>>, timed: List<Heard> = emptyList()): List<List<Int>>? {
    val split = lines.map { if (it.isEmpty()) emptyList() else it.split(" ") }
    val words = split.flatten()
    val lineOf = split.flatMapIndexed { i, line -> line.map { i } }
    val ranked = ears.map { findWords(words, it) }.sortedByDescending { hits -> hits.count { it != null } }
    val best = ranked.firstOrNull() ?: return null
    val sure = best.mapIndexed { i, hit -> val other = ranked.getOrNull(1)?.get(i); hit != null && other != null && abs(hit.from - other.from) <= 10 }
    ranked.getOrNull(1)?.let { other ->
        val next = DoubleArray(words.size)
        var at = Double.POSITIVE_INFINITY
        for (i in words.indices.reversed()) { next[i] = at; best[i]?.let { at = it.from.toDouble() } }
        var done = -1
        for (i in words.indices) {
            val hit = other[i]
            if (best[i] == null && hit != null && hit.from > done && hit.from < next[i]) best[i] = hit
            best[i]?.let { done = it.from }
        }
    }
    // verses the listener missed say nothing about whether these are the words of this song
    val wholePace = paceOf(best)
    val missed = BooleanArray(words.size)
    var n = 0
    while (n < words.size) {
        val to = (n until words.size).firstOrNull { best[it] != null } ?: words.size
        if (to - n >= 12 && missedThere(to - n, if (n > 0) best[n - 1]!!.to else 0, best.getOrNull(to)?.from ?: Int.MAX_VALUE, ears, wholePace)) missed.fill(true, n, to)
        n = to + 1
    }
    var first = 0
    var linesHit = 0
    var linesMissed = 0
    val silent = mutableListOf<Boolean>()
    split.forEach { line ->
        val hits = line.indices.count { best[first + it] != null }
        if (line.isNotEmpty() && hits.toDouble() / line.size >= 0.34) linesHit += 1
        else if (line.isNotEmpty() && line.indices.all { missed[first + it] }) linesMissed += 1
        silent += line.isNotEmpty() && hits.toDouble() / line.size < 0.25
        first += line.size
    }
    val found = best.count { it != null }
    if (found < 12 && linesMissed > 0 || found.toDouble() / max(missed.count { !it }, 1) < 0.4 || linesHit.toDouble() / (split.count { it.isNotEmpty() } - linesMissed) < 0.55) return null
    // several words at one moment: the listener knew the words there, but not when they were sung
    val heaped = best.mapIndexed { i, hit -> val before = best.getOrNull(i - 1); val after = best.getOrNull(i + 1); hit != null && before != null && after != null && after.from - before.from < 12 }
    for (i in best.indices) if (heaped[i] || heaped.getOrElse(i - 1) { false } || heaped.getOrElse(i + 1) { false }) best[i] = null
    if (timed.isNotEmpty()) fillFromTimed(best, words, lineOf, silent, timed, sure)
    dropChance(best)
    // words nobody heard go at the pace of this song at most
    val paces = best.indices.mapNotNull { i -> val a = best[i]; val b = best.getOrNull(i + 1); if (a != null && b != null && lineOf[i] == lineOf[i + 1]) b.from - a.from else null }.sorted()
    val pace = if (paces.size < 20) 30.0 else paces[paces.size / 2].coerceIn(15, 30).toDouble()
    val starts = best.map { it?.from }.toMutableList()
    val ends = best.map { it?.to }.toMutableList()
    var i = 0
    while (i < words.size) {
        if (starts[i] == null) {
            var to = i
            while (to < words.size && starts[to] == null) to += 1
            val from = if (i > 0) min(ends[i - 1]!!, starts.getOrNull(to) ?: Int.MAX_VALUE).toDouble() else max((starts.getOrNull(to) ?: 0) - (to - i) * pace, 0.0)
            // a missed verse has its breaths too
            val usual = if (missed[i] && missed[to - 1]) max(wholePace, pace) else pace
            val each = if (to < words.size) min(max(starts[to]!! - from, 0.0) / (to - i), usual) else usual
            // words that open the next heard word's line wait for it, or that line would start in the pause before it
            val pause = if (to < words.size) max(starts[to]!! - from - (to - i) * each, 0.0) else 0.0
            for (k in i until to) {
                val at = from + if (lineOf[k] == lineOf.getOrNull(to)) pause else 0.0
                starts[k] = jsRound(at + (k - i) * each); ends[k] = jsRound(at + (k - i + 1) * each)
            }
            i = to - 1
        }
        i += 1
    }
    first = 0
    return split.map { line ->
        val at = starts.subList(first, first + line.size).map { it!! }
        first += line.size
        if (line.isEmpty()) emptyList() else at + max(ends[first - 1]!!, at.last())
    }
}

private fun jsRound(value: Double) = value.roundToInt() // halves go up, as in a browser

/** Puts exact word times on the rows. False (and nothing changed) when the times are for other lyrics. */
fun useWordTimes(rows: List<LyricRow>, words: List<List<Int>>?, at: List<Double>?): Boolean {
    if (words == null || words.size != rows.size) return false
    val fits = rows.indices.all { i ->
        (at == null || abs(rows[i].t * 100 - at[i]) <= 1) && max(words[i].size - 1, 0) == if (rows[i].main.isEmpty()) 0 else rows[i].main.split(" ").size
    }
    if (!fits) return false
    var done = 0.0
    rows.forEachIndexed { i, row ->
        val was = row.t
        val times = words[i].map { it / 100.0 }
        if (times.size < 2) {
            // an ad-lib on its own belongs to the line after it, so it doesn't light up through a long intro
            val next = words.drop(i + 1).firstOrNull { it.size > 1 }
            row.t = if (at == null) max(done, next?.let { it[0] / 100.0 - 2.5 } ?: 0.0) else max(row.t, done)
            return@forEachIndexed
        }
        val sung = times.dropLast(1)
        val end = times.last()
        row.words = sung
        row.end = end
        row.t = max(sung[0] - 0.05, if (i > 0) rows[i - 1].t + 0.05 else 0.0)
        row.adlibs.forEach { adlib ->
            val after = adlib.after
            adlib.t = when {
                after == null -> adlib.t + row.t - was
                after >= sung.size -> end
                after > 0 -> (sung[after - 1] + sung[after]) / 2
                else -> row.t
            }
        }
        done = end
    }
    for (i in rows.size - 2 downTo 0) rows[i].t = min(rows[i].t, rows[i + 1].t)
    rows.forEachIndexed { i, row ->
        val next = rows.getOrNull(i + 1) ?: return@forEachIndexed
        row.adlibs.forEach { it.t = max(min(it.t, next.t - 0.3), row.t) }
    }
    return true
}

private val OFFSET = Regex("""^\s*\[offset:\s*([+-]?\d+)\s*]""", RegexOption.IGNORE_CASE)
private val STAMP = Regex("""\[(\d+):(\d+(?:[.:]\d+)?)]""")
private val ANY_STAMP = Regex("""\[\d+:[\d.:]+]|<\d+:[\d.:]+>""")

fun parseLrc(text: String): List<LyricLine> {
    val lines = mutableListOf<LyricLine>()
    var shift = 0.0
    text.split("\r\n", "\n").forEach { raw ->
        val offset = OFFSET.find(raw)
        if (offset != null) { shift = offset.groupValues[1].toDouble() / 1000; return@forEach }
        val line = raw.replace(ANY_STAMP, " ").replace(SPACES, " ").trim()
        STAMP.findAll(raw).forEach { lines += LyricLine(it.groupValues[1].toDouble() * 60 + it.groupValues[2].replace(":", ".").toDouble(), line) }
    }
    lines.forEach { it.t -= shift }
    return if (lines.any { it.text.isNotEmpty() }) lines.sortedBy { it.t } else emptyList()
}

fun pickSynced(versions: List<LrcVersion>, duration: Double): LrcVersion? =
    if (duration <= 0) null else versions.filter { abs(it.duration - duration) <= 3 }.minByOrNull { abs(it.duration - duration) }

fun lyricLineAt(rows: List<LyricRow>, time: Double): Int {
    var index = -1
    while (index + 1 < rows.size && rows[index + 1].t <= time) index += 1
    return index
}

/** How much of a row's words have been sung, counted in letters: 0 at its start, 1 at its end. */
fun lyricLetters(row: LyricRow, time: Double): Double {
    val words = row.words ?: return min(max((time - row.t) / (row.sung * 0.85), 0.0), 1.0) * row.main.length
    val texts = row.main.split(" ")
    var i = words.size - 1
    while (i > 0 && words[i] > time) i -= 1
    val last = i + 1 == words.size
    val long = texts[i].length
    val room = max((if (last) row.end else words[i + 1]) - words[i], 0.04)
    val takes = 0.1 + long * 0.06
    // runs on into the next word, and waits at the end of a word only when the voice really pauses
    val pauses = room > takes + 0.35
    val through = ((time - words[i]) / if (pauses) takes else room).coerceIn(0.0, 1.0)
    return texts.take(i).sumOf { it.length + 1 } + (if (pauses || last) long else long + 1) * (if (pauses) 1 - (1 - through) * (1 - through) else through)
}

/** The line is over and the next one is far off: it doesn't stay lit through a long instrumental. */
fun lyricRests(rows: List<LyricRow>, index: Int, time: Double): Boolean {
    val row = rows.getOrNull(index) ?: return false
    return row.words != null && time > row.end + 2 && (rows.getOrNull(index + 1)?.t ?: Double.POSITIVE_INFINITY) > row.end + 2.4
}

class TimedLyrics(val rows: List<LyricRow>, val fromVoice: Boolean, val exact: Boolean)

/** Same order of trust as the site: heard word times first, then the timed file for this length. */
fun timeLyrics(text: String, synced: List<LrcVersion>, seconds: Double, ears: List<List<Heard>>?, words: List<List<Int>>?, at: List<Double>?): TimedLyrics {
    val textRows = if (ears != null) lyricTextRows(text) else emptyList()
    val byEar = if (textRows.isNotEmpty()) lyricTimesByEar(textRows.map { it.main }, ears!!, timedWords(synced, seconds)) else null
    if (byEar != null && useWordTimes(textRows, byEar, null)) return TimedLyrics(textRows, fromVoice = true, exact = true)
    val rows = pickSynced(synced, seconds)?.let { lyricRows(parseLrc(it.lrc)) } ?: emptyList()
    return TimedLyrics(rows, fromVoice = false, exact = useWordTimes(rows, words, at))
}

// which version's words

class FittingLyrics(val index: Int, val text: String, val score: Double)

private class Block { val lines = mutableListOf<String>(); val words = mutableListOf<String>(); var hits = 0; var room = 0; var unsung = false; var missed = false }

/** Lyrics as this file sings them: a verse of another version (nobody sings it here, and there is no time for it either) is left out. Null when they are not this song's words. */
private fun fitLyrics(text: String, heard: List<Heard>, seconds: Double): Pair<String, Double>? {
    val blocks = mutableListOf<Block>()
    var fresh = true
    for (line in text.lines().map { it.trim() }) {
        if (line.isEmpty()) { fresh = true; continue }
        if (fresh || SECTION.matches(line) || blocks.last().lines.size >= 4) { blocks += Block(); fresh = false }
        blocks.last().lines += line
        lyricTextRows(line).forEach { if (it.main.isNotEmpty()) blocks.last().words += it.main.split(" ") }
    }
    val hits = findWords(blocks.flatMap { it.words }, heard)
    val pace = paceOf(hits)
    val end = max((seconds * 100).toInt(), heard.lastOrNull()?.to ?: 0)
    var first = 0
    for (block in blocks) {
        val from = first
        first += block.words.size
        block.hits = hits.subList(from, first).count { it != null }
        if (block.words.size >= 6 && block.hits.toDouble() / block.words.size < 0.2) {
            val before = hits.subList(0, from).lastOrNull { it != null }?.to ?: 0
            val after = hits.subList(first, hits.size).firstOrNull { it != null }?.from ?: Int.MAX_VALUE
            block.room = min(after, end) - before
            block.unsung = heard.count { it.from >= before && it.to <= after } < block.words.size * 0.4
        }
    }
    // a line or two is more likely to have been misheard than to be missing
    var i = 0
    while (i < blocks.size) {
        val run = blocks.drop(i).takeWhile { it.unsung }
        if (run.sumOf { it.words.size } < 30) run.forEach { it.unsung = false }
        else {
            // before the first and after the last heard words, as much as there is time for
            var fits = run
            while (fits.isNotEmpty() && fits.sumOf { it.words.size } * pace * 0.8 > run[0].room)
                fits = if (i == 0) fits.drop(1) else if (i + run.size == blocks.size) fits.dropLast(1) else emptyList()
            fits.forEach { it.unsung = false; it.missed = true }
        }
        i += run.size + 1
    }
    val kept = blocks.filterNot { it.unsung }
    val found = kept.sumOf { it.hits }
    val count = kept.sumOf { if (it.missed) 0 else it.words.size }
    val covered = found.toDouble() / max(heard.size, 1)
    val whole = if (kept.size < blocks.size && covered < 0.45) null else kept.joinToString("\n") { it.lines.joinToString("\n") } to found.toDouble() / max(count, 1) * covered
    val part = if (heard.size < first * 0.6) fitPart(blocks.flatMap { it.lines }, heard, seconds) else null
    return if (part != null && (whole == null || whole.second < part.second)) part else whole
}

/** A snippet or a partial leak: the stretch of the lyrics that is sung in it. */
private fun fitPart(lines: List<String>, heard: List<Heard>, seconds: Double): Pair<String, Double>? {
    val words = mutableListOf<String>()
    val lineOf = mutableListOf<Int>()
    lines.forEachIndexed { i, line -> lyricTextRows(line).forEach { row -> if (row.main.isNotEmpty()) row.main.split(" ").forEach { words += it; lineOf += i } } }
    val hits = findWords(words, heard, part = true)
    val found = hits.count { it != null }
    if (found < 12) return null
    val first = hits.indexOfFirst { it != null }
    val last = hits.indexOfLast { it != null }
    var from = lineOf[first]
    var to = lineOf[last]
    val covered = found.toDouble() / heard.size
    val sung = found.toDouble() / lineOf.count { it in from..to }
    // lines that had the time to be sung before or after it may just not have been heard: they stay
    val pace = paceOf(hits) * 0.8
    val end = max(seconds * 100, heard.last().to.toDouble())
    while (from > 0 && (first - lineOf.indexOfFirst { it >= from - 1 }) * pace <= hits[first]!!.from) from -= 1
    while (to < lines.lastIndex && (lineOf.indexOfLast { it <= to + 1 } - last) * pace <= end - hits[last]!!.to) to += 1
    return if (covered < 0.45 || sung < 0.45) null else lines.subList(from, to + 1).joinToString("\n") to sung * covered
}

/** Lyrics laid over what was heard. [at] is the place among the heard words for each word of the lyrics, or -1. */
private class Laid(val lines: List<String>, heard: List<Heard>, part: Boolean = false) {
    val words = mutableListOf<String>()
    val lineOf = mutableListOf<Int>()
    init { lines.forEachIndexed { i, line -> lyricTextRows(line).forEach { row -> if (row.main.isNotEmpty()) row.main.split(" ").forEach { words += it; lineOf += i } } } }
    val at = places(words, heard, part)
    val count = at.count { it >= 0 }
}

private fun places(words: List<String>, heard: List<Heard>, part: Boolean): List<Int> {
    var next = 0
    return findWords(words, heard, part).map { hit ->
        if (hit == null) return@map -1
        while (heard[next] !== hit) next += 1
        next
    }
}

private class SungLine(val line: Int, val size: Int, val at: List<Int>) { val share get() = at.size.toDouble() / size }

/** The lines that are sung in this piece and how many words they have, or null. */
private fun sungIn(known: Laid, piece: List<Heard>): Pair<List<String>, Int>? {
    val at = places(known.words, piece, true)
    val all = known.lineOf.indices.groupBy { known.lineOf[it] }.map { (line, words) -> SungLine(line, words.size, words.map { at[it] }.filter { it >= 0 }) }
    var first = all.indexOfFirst { it.share >= 0.5 }
    var last = all.indexOfLast { it.share >= 0.5 }
    if (first < 0) return null
    // the line before or after can be half misheard: it belongs when its words are there to be sung
    fun fits(one: SungLine?, spare: Int) = one != null && one.share >= 0.3 && spare >= one.size * 0.6
    if (fits(all.getOrNull(first - 1), all[first].at.first())) first -= 1
    if (fits(all.getOrNull(last + 1), piece.size - 1 - all[last].at.last())) last += 1
    val run = all.subList(first, last + 1)
    val hits = run.flatMap { it.at }
    val size = run.sumOf { it.size }
    if (hits.size < 12 || hits.size.toDouble() / size < 0.5 || hits.size.toDouble() / (hits.last() - hits.first() + 1) < 0.5) return null
    return known.lines.subList(all[first].line, all[last].line + 1) to size
}

private fun withOneRepeat(now: Laid, known: Laid, heard: List<Heard>): Laid? {
    val marks = listOf(-1 to -1) + now.at.mapIndexed { i, at -> i to at }.filter { it.second >= 0 } + (now.words.size to heard.size)
    marks.zipWithNext { (before, from), (after, to) ->
        val free = to - from - 1
        // words that were only misheard have lyrics waiting in the same place
        if (free < 12 || after - before - 1 > free * 0.4) return@zipWithNext
        val place = if (before >= 0) now.lineOf[before] + 1 else if (after < now.words.size) now.lineOf[after] else now.lines.size
        var start = from + 1
        for (end in start + 1..to) {
            // a long pause parts one stretch from the next
            if (end < to && heard[end].from - heard[end - 1].to < 500) continue
            val sung = if (end - start >= 12) sungIn(known, heard.subList(start, end)) else null
            start = end
            val (lines, size) = sung ?: continue
            val next = Laid(now.lines.take(place) + lines + now.lines.drop(place), heard)
            if (next.count - now.count >= max(10.0, size * 0.4)) return next
        }
    }
    return null
}

/** Some files play a part of the song again, which the lyrics have only once. Every stretch that was heard but has no lines of its own gets a copy of the lines that are sung in it. */
private fun addRepeats(text: String, heard: List<Heard>): String {
    val known = Laid(text.lines(), heard)
    var now = known
    // each round adds one stretch. No file repeats itself more often than this
    for (round in 1..8) now = withOneRepeat(now, known, heard) ?: break
    return now.lines.joinToString("\n")
}

/** Which of these lyrics are sung in the file [ears] listened to, or null when none are. */
fun chooseLyrics(texts: List<String>, ears: List<List<Heard>>, seconds: Double = 0.0): FittingLyrics? {
    var best: FittingLyrics? = null
    texts.forEachIndexed { i, text ->
        val (fit, score) = fitLyrics(text, ears.firstOrNull() ?: return null, seconds) ?: return@forEachIndexed
        if (score > (best?.score ?: -1.0) && lyricTimesByEar(lyricTextRows(fit).map { it.main }, ears) != null) best = FittingLyrics(i, fit, score)
    }
    return best?.let { FittingLyrics(it.index, addRepeats(it.text, ears[0]), it.score) }
}

/** What was heard, as lines: for a version nobody has written down. */
fun heardLyrics(heard: List<Heard>): String {
    if (heard.size < 12) return ""
    val lines = mutableListOf<String>()
    val line = mutableListOf<String>()
    heard.forEachIndexed { i, word ->
        line += word.word.filter { it !in "()[]" }
        val pause = if (i + 1 < heard.size) heard[i + 1].from - word.to else Int.MAX_VALUE
        if (pause < 60 && !(line.size >= 7 && pause >= 20) && line.size < 12) return@forEachIndexed
        line.filter { it.isNotEmpty() }.joinToString(" ").takeIf { it.isNotEmpty() }?.let { lines += it.replaceFirstChar(Char::uppercase) }
        line.clear()
    }
    return lines.joinToString("\n")
}

private val GENIUS_WORDS = Regex("""JSON\.parse\('([\s\S]*?)'\)\)""")
private val GENIUS_BODY = Regex("""rg_embed_body[^>]*>([\s\S]*?)<div class="rg_embed_footer""")
private val NUMBERED = Regex("&#(x?)([0-9a-fA-F]+);")

/** The words in the script Genius gives out for showing a song elsewhere. Empty when it holds none. */
fun geniusLyrics(script: String): String {
    val packed = GENIUS_WORDS.find(script)?.groupValues?.get(1)?.replace(Regex("""\\([\s\S])"""), "$1") ?: return ""
    val html = runCatching { kotlinx.serialization.json.Json.decodeFromString<String>(packed) }.getOrNull() ?: return ""
    val body = GENIUS_BODY.find(html)?.groupValues?.get(1) ?: return ""
    val text = body.replace(Regex("[\r\n]+"), "").replace(Regex("<br\\s*/?>"), "\n").replace("</p>", "\n\n").replace(Regex("<[^>]*>"), "")
        .replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&nbsp;", " ")
        .replace(NUMBERED) { found -> found.groupValues[2].toIntOrNull(if (found.groupValues[1].isEmpty()) 10 else 16)?.takeIf(Character::isValidCodePoint)?.let { String(Character.toChars(it)) } ?: "" }
    return text.replace("&amp;", "&").lines().joinToString("\n") { it.trim() }.trim()
}
