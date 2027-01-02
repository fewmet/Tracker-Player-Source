package app.trackerplayer.core

import kotlinx.serialization.json.*
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.util.zip.GZIPInputStream
import kotlin.random.Random

/** Every rule must give the answer the site itself gave (fixtures/make.js saves them). */
class SameAsSiteTest {
    @Test fun momentsOfAnEdit() {
        val edit = SongEdit.of("""{"parts":[{"a":10,"b":20,"in":0,"out":0},{"a":30,"b":40,"in":0,"out":2}],"length":50}""")!!
        assertEquals(listOf(10.0, 32.0, 40.0), listOf(0.0, 12.0, 99.0).map(edit::toFile)); assertEquals(listOf(0.0, 10.0, 15.0, 20.0), listOf(5.0, 25.0, 35.0, 50.0).map(edit::fromFile)); assertEquals(50.0, edit.length, 0.0)
        // the end moved in front of the middle, with silence between them
        val moved = SongEdit.of("""{"parts":[{"a":30,"b":40},{"a":10,"b":20,"gap":2}],"length":50}""")!!
        assertEquals(listOf(30.0, 35.0, 10.0, 11.0, 20.0), listOf(0.0, 5.0, 11.0, 13.0, 99.0).map(moved::toFile)); assertEquals(listOf(5.0, 13.0, 0.0, 0.0, 22.0), listOf(35.0, 11.0, 5.0, 25.0, 45.0).map(moved::fromFile))
        // a part on the other track that plays under the first one, and one after both
        val two = SongEdit.of("""{"parts":[{"a":0,"b":10},{"a":20,"b":22,"gap":-5,"track":1},{"a":30,"b":35,"gap":3}],"length":50}""")!!
        assertEquals(listOf(8.0, 31.0, 6.0, 11.0), listOf(two.toFile(8.0), two.toFile(11.0), two.fromFile(21.0), two.fromFile(31.0))); assertEquals(listOf(20.0, 22.0, 15.0), listOf(edit.plays, moved.plays, two.plays))
        assertEquals(null, SongEdit.of("""{"parts":null,"length":50}""")); assertEquals(null, SongEdit.of("nonsense"))
    }
    @Test fun editsFollowAnAccount() {
        fun edit(fade: Int) = SongEdit.of("""{"parts":[{"a":1,"b":9.123456789,"in":$fade,"track":1}],"length":50}""")!!
        val mine = mapOf("old" to EditSync.Mine("/stream/a", edit(0), null), "sent" to EditSync.Mine("/stream/b", edit(0), 0), "new" to EditSync.Mine("/stream/c", edit(0), 90), "lost" to EditSync.Mine("", edit(0), null))
        val gone = mapOf("gone" to EditSync.Gone("/stream/d", 95))
        fun sent(first: Boolean) = EditSync.outgoing(mine, gone, first, 100).associate { it.jsonObject.getValue("key").jsonPrimitive.content to it.jsonObject }
        assertEquals(setOf("old", "new", "gone"), sent(false).keys); assertEquals(setOf("old", "sent", "new", "gone"), sent(true).keys)
        assertEquals(JsonPrimitive(10L), sent(false)["new"]!!["age"]); assertEquals(JsonNull, sent(false)["old"]!!["age"]); assertEquals(JsonNull, sent(false)["gone"]!!["parts"])
        // what goes out comes back the same
        val back = EditSync.answer(Json.parseToJsonElement(buildJsonObject { put("edits", EditSync.outgoing(mine, gone, true, 100)) }.toString()).jsonObject)!!
        assertEquals(4, back.size); assertEquals(true, back.first { it.key == "new" }.edit!!.soundsLike(edit(0))); assertEquals(null, back.first { it.key == "gone" }.edit)
        assertEquals(null, EditSync.answer(buildJsonObject { put("ok", true) }))
        fun isNew(edit: SongEdit?, mine: EditSync.Mine?, gone: EditSync.Gone? = null) = EditSync.isNew(EditSync.Theirs("k", "/stream/a", edit), mine, gone)
        assertEquals(listOf(true, false, true, false), listOf(isNew(edit(0), null), isNew(edit(0), mine["sent"]), isNew(edit(3), mine["sent"]), isNew(edit(3), mine["new"])))
        assertEquals(listOf(true, false, false), listOf(isNew(null, mine["sent"]), isNew(null, null), isNew(edit(0), null, gone["gone"])))
    }
    @Test fun savedFilesAreNamedLikeTheTitle() {
        val song = Song(buildJsonObject { put("name", "⭐ Luh geëky [V2]\n(feat. Yeat) (prod. Sserotonin & flansie)"); put("era", "x") })
        val rules = TitleRules()
        assertEquals(songHeading(song, rules) to "prod. Sserotonin & flansie", fileTags(song, rules)); assertFalse("prod." in fileTags(song, rules).first)
        assertEquals("Luh geëky [V2] (prod. Sserotonin & flansie)", fileTags(song, TitleRules(rules.on + ("prod" to true) + ("feat" to false), true)).first)
    }
    @Test fun scrobbleAt() = assertEquals(listOf(20.0, 20.0, 50.0, 240.0), listOf(0.0, 30.0, 100.0, 600.0).map { scrobbleAt(it) })
    private val lists = site.getValue("lists").jsonObject.mapValues { (_, songs) -> songs.jsonArray.map { Song(it.jsonObject) } }
    private fun JsonElement.texts() = jsonArray.map { it.jsonPrimitive.content }

    @Test fun songsAndEras() = site.getValue("checks").jsonObject.forEach { (list, check) ->
        val songs = lists.getValue(list)
        val rules = mapOf("usual" to ShowRules(), "hidden" to ShowRules(hideSnippets = true, hidePartial = true), "all" to ShowRules(showUnavailable = true))
        check.jsonObject.getValue("settings").jsonObject.forEach { (name, wanted) ->
            val rule = rules.getValue(name)
            val visible = rule.visible(songs)
            assertEquals("$list $name", wanted.jsonObject.getValue("visible").texts(), visible.map { it.key })
            assertEquals(wanted.jsonObject.getValue("playable").jsonPrimitive.int, visible.count(rule::playable))
            val eras = erasOf(visible)
            wanted.jsonObject.getValue("eras").jsonArray.map { it.jsonObject }.forEachIndexed { i, era ->
                assertEquals(era.getValue("era").jsonPrimitive.content, eras[i].name)
                assertEquals(era.getValue("text").jsonPrimitive.content, eras[i].countText)
                assertEquals(era.getValue("more").jsonPrimitive.int, eras[i].more)
                assertEquals(era.getValue("year").jsonPrimitive.intOrNull ?: 0, eras[i].year)
            }
        }
    }

    /** fixtures/versions.js: IDGAF alone, with Ken Carson and with Drake, a snippet of it, both HO TELs, and songs with a verse the listener missed. */
    @Test fun everyVersionGetsItsOwnWords() {
        val saved = Json.parseToJsonElement(File("../../fixtures/versions.json").readText()).jsonObject
        val lyrics = saved.getValue("lyrics").jsonObject.mapValues { it.value.jsonPrimitive.content }
        val names = lyrics.keys.toList()
        saved.getValue("answers").jsonObject.forEach { (name, element) ->
            val answer = element.jsonObject
            val times = JsonObject(mapOf("ears" to saved.getValue("ears").jsonObject.getValue(name)))
            val ears = LyricFiles.ears(times)!!
            val best = chooseLyrics(lyrics.values.toList(), ears, saved.getValue("seconds").jsonObject[name]?.jsonPrimitive?.double ?: 0.0)
            assertEquals(name, answer.getValue("best").jsonPrimitive.contentOrNull, best?.let { names[it.index] })
            assertEquals(name, answer.getValue("text").jsonPrimitive.content, best?.text ?: "")
            assertEquals(name, answer.getValue("score").jsonPrimitive.double, best?.score ?: 0.0, 0.0001)
            assertEquals(name, answer.getValue("heard").jsonPrimitive.content, heardLyrics(ears[0]))
            assertTrue(name, timeLyrics(best?.text ?: heardLyrics(ears[0]), emptyList(), 0.0, ears, null, null).fromVoice)
            assertEquals(name, answer.getValue("times").toString(), lyricTimesByEar(lyricTextRows(best?.text ?: "").map { it.main }, ears).toString().replace(" ", ""))
        }
        val genius = saved.getValue("genius").jsonObject
        assertEquals(genius.getValue("lines").texts(), geniusLyrics(genius.getValue("script").jsonPrimitive.content).lines().filter { it.isNotEmpty() })
        assertEquals("", geniusLyrics("<!DOCTYPE html>"))
        assertEquals(null, chooseLyrics(listOf(""), LyricFiles.ears(JsonObject(mapOf("ears" to saved.getValue("ears").jsonObject.getValue("open"))))!!))
    }

    @Test fun shufflingReleasedLeavesThrowawaysOut() {
        fun songs(vararg kinds: String) = kinds.mapIndexed { i, kind -> Song(buildJsonObject { put("name", "s$i"); put("section", "Released"); put("era", "x"); put("type", kind); put("link", "/stream/$i") }) }
        val queue = PlayQueue(Random(1)) {}
        queue.setSongs(songs("Album Track", "Hosted Throwaway", "Feature", "SoundCloud Throwaway"), ShowRules())
        queue.playAll(emptyList(), shuffle = true)
        assertEquals(listOf("s0", "s2"), (listOf(queue.current!!) + queue.items.map { it.song }).map { it.name }.sorted())
        queue.playAll(emptyList(), shuffle = false)
        assertEquals(4, queue.items.size + 1)
        queue.setSongs(songs("Hosted Throwaway", "Other"), ShowRules())
        queue.playAll(emptyList(), shuffle = true)
        assertEquals(2, queue.items.size + 1)
    }

    @Test fun largeCovers() = assertEquals(listOf("/sheet-image?artist=ken&era=X&v=2&large=1", "https://a/1200x1200bb.jpg", "https://a/b.png", ""),
        listOf("/sheet-image?artist=ken&era=X&v=2", "https://a/600x600bb.jpg", "https://a/b.png", "").map(::largeCover))

    @Test fun titles() = site.getValue("checks").jsonObject.forEach { (list, check) ->
        val rules = TitleRules()
        check.jsonObject.getValue("titles").jsonArray.forEachIndexed { i, wanted ->
            val song = lists.getValue(list)[i]
            assertEquals(wanted.texts(), listOf(songHeading(song, rules), songCredits(song, rules), stripEmoji(song.name), song.unavailable, trackSeconds(song.length).toString()))
        }
        val long = rules.copy(on = rules.on + ("prod" to true))
        check.jsonObject.getValue("headings").jsonArray.forEachIndexed { i, wanted -> assertEquals(wanted.texts(), splitHeading(lists.getValue(list)[i], long).toList()) }
    }

    @Test fun search() = site.getValue("checks").jsonObject.forEach { (list, check) ->
        val visible = ShowRules().visible(lists.getValue(list))
        check.jsonObject.getValue("search").jsonObject.forEach { (query, wanted) ->
            assertEquals("$list: $query", wanted.texts(), searchSongs(query, visible).take(60).map { it.key })
        }
    }

    @Test fun covers() = site.getValue("covers").jsonObject.forEach { (artist, saved) ->
        fun map(name: String) = saved.jsonObject.getValue(name).jsonObject.mapValues { it.value.jsonPrimitive.content }
        val covers = Covers(map("found"), map("hand"))
        val moving = map("moving")
        val eras = erasOf(ShowRules().visible(lists.getValue(artist)))
        saved.jsonObject.getValue("answers").jsonArray.forEachIndexed { i, wanted ->
            assertEquals(wanted.texts(), listOf(eras[i].name, covers.of(eras[i].name, eras[i].songs[0]), movingCoverFor(moving, eras[i].name)))
        }
    }

    @Test fun lyrics() = site.getValue("lyrics").jsonArray.map { it.jsonObject }.forEach { saved ->
        val name = saved.getValue("name").jsonPrimitive.content
        val lyrics = saved.getValue("lyrics").jsonObject
        val timed = LyricFiles.time(lyrics, saved.getValue("seconds").jsonPrimitive.double, saved["times"] as? JsonObject)
        val wanted = saved.getValue("answer").jsonObject
        assertEquals(name, wanted.getValue("fromVoice").jsonPrimitive.boolean, timed.fromVoice)
        assertEquals(name, wanted.getValue("exact").jsonPrimitive.boolean, timed.exact)
        assertEquals(name, wanted.getValue("rows").jsonArray.size, timed.rows.size)
        wanted.getValue("rows").jsonArray.map { it.jsonObject }.forEachIndexed { i, row ->
            val mine = timed.rows[i]
            assertEquals(name, row.getValue("main").jsonPrimitive.content, mine.main)
            assertEquals("$name row $i", row.getValue("t").jsonPrimitive.double, mine.t, 0.001)
            assertEquals(name, (row["words"] as? JsonArray)?.map { it.jsonPrimitive.double }, mine.words)
            val adlibs = row.getValue("adlibs").jsonArray.map { it.jsonObject }
            assertEquals(name, adlibs.map { it.getValue("text").jsonPrimitive.content }, mine.adlibs.map { it.text })
            adlibs.forEachIndexed { a, adlib -> assertEquals("$name row $i", adlib.getValue("t").jsonPrimitive.double, mine.adlibs[a].t, 0.001) }
        }
    }

    @Test fun lettersFollowTheWords() {
        val row = LyricRow(1.0, 1.0, "one two", mutableListOf()).apply { words = listOf(1.0, 2.0); end = 3.0 }
        assertEquals(0.0, lyricLetters(row, 1.0), 0.001)
        assertEquals(3.0, lyricLetters(row, 1.9), 0.001)
        assertEquals(4.0, lyricLetters(row, 2.0), 0.001)
        assertEquals(7.0, lyricLetters(row, 9.0), 0.001)
    }

    @Test fun sortingInsideAnEra() {
        val songs = listOf(listOf("b", "Snippet", "Lossless", "0:30"), listOf("★ C", "OG File", "CD Quality", "2:00"), listOf("a", "Full", "High Quality", "3:10"), listOf("Ä2", "OG File", "Lossless", ""), listOf("d", "Rumored", "", "9:00"), listOf("e", "OG File", "CD Quality", "2:00"))
            .map { (name, leak, quality, length) -> Song(JsonObject(mapOf("name" to name, "availableLength" to leak, "quality" to quality, "length" to length, "era" to "x").mapValues { JsonPrimitive(it.value) })) }
        for ((how, wanted) in listOf(EraSort.TRACKER to "b★aÄde", EraSort.LEAK to "Ä★eabd", EraSort.QUALITY to "Äb★ead", EraSort.LENGTH to "a★ebÄd", EraSort.NAME to "aÄb★de"))
            assertEquals(how.key, wanted, how.sorted(songs).joinToString("") { it.name.take(1) })
        val queue = PlayQueue(Random(1)) { }
        queue.setSongs(songs, ShowRules())
        queue.sortEra(EraSort.LEAK)
        queue.playAll(listOf("x"), false)
        assertEquals("Ä2", queue.current?.name)
        queue.sortEra(EraSort.NAME)
        assertEquals("b", queue.items.first().song.name)
    }

    @Test fun queue() {
        val songs = ShowRules().visible(lists.getValue("ken"))
        val playable = songs.filter { it.unavailable.isEmpty() }
        val heard = mutableListOf<Song>()
        val queue = PlayQueue(Random(1)) { heard += it }
        queue.setSongs(lists.getValue("ken"), ShowRules())
        assertEquals(10, queue.items.size)
        val third = queue.items[2]
        val order = queue.items.map { it.song.key }
        queue.remove(2)
        assertTrue(queue.items.none { it.song == third.song })
        queue.restore(third, 2)
        assertEquals(order, queue.items.take(10).map { it.song.key })

        // in order: an era plays from its first song to its last, then starts again
        val era = playable.first().era
        val inEra = playable.filter { it.era == era }
        queue.playAll(listOf(era), shuffle = false)
        repeat(inEra.size) { queue.next() }
        assertEquals(inEra + inEra[0], heard)

        // several picked eras: every song of theirs, and none of another
        val names = playable.map { it.era }.distinct().take(3)
        val both = playable.filter { it.era in names }.map { it.key }.toSet()
        heard.clear()
        queue.playAll(names, shuffle = true)
        assertEquals("3 eras", queue.era)
        repeat(both.size - 1) { queue.next() }
        assertEquals(both, heard.map { it.key }.toSet())

        // shuffle plays every song once before any comes back
        heard.clear()
        queue.playAll(emptyList(), shuffle = true)
        repeat(playable.distinctBy { it.key }.size - 1) { queue.next() }
        assertEquals(playable.distinctBy { it.key }.size, heard.map { it.key }.toSet().size)

        // what is added by hand goes first and survives another era
        val mine = playable[5]
        queue.playAll(listOf(era), shuffle = false)
        queue.add(mine)
        assertEquals(mine, queue.upNext)
        queue.playAll(emptyList(), shuffle = false)
        assertEquals(mine, queue.upNext)

        // a playlist plays its own songs, then autoplay goes on
        heard.clear()
        queue.clearManual()
        val list = playable.drop(20).distinctBy { it.key }.take(3)
        queue.playPlaylist("a", "A", list, from = list[1], shuffled = false)
        queue.next(); queue.next()
        assertEquals(listOf(list[1], list[2], list[0]), heard)
        queue.previous()
        assertEquals(list[2], heard.last())
        queue.next()
        assertTrue(queue.playlist == null && queue.items.isNotEmpty())
    }

    companion object {
        val site: JsonObject = GZIPInputStream(File("../../fixtures/site.json.gz").inputStream()).bufferedReader().use { Json.parseToJsonElement(it.readText()).jsonObject }
    }
}
