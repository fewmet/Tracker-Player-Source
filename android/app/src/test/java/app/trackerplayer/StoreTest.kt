package app.trackerplayer

import org.junit.Assert.assertEquals
import org.junit.Test

class StoreTest {
    private val account = mapOf(
        "trackerPlaylists" to """[{"id":"a","name":"Mine","songs":[{"name":"x","added":"by a newer site"}]}]""",
        "trackerPlaylists:ken" to "[]", "trackerTitleParts" to """{"feat":false}""", "trackerHideEmoji" to "1",
    )

    @Test fun oneChangeLeavesTheRestAlone() {
        val device = account + ("trackerHideEmoji" to "0")
        assertEquals(device, Store.combine(account, device, setOf("trackerHideEmoji"), first = false))
        assertEquals(account, Store.combine(account, device, emptySet(), first = false))
    }

    @Test fun firstLoginKeepsBothSidesPlaylists() {
        val device = mapOf("trackerPlaylists" to """[{"id":"b","name":"Phone","songs":[]},{"id":"c","name":"mine","songs":[]}]""", "trackerHideEmoji" to "0", "trackerMixArtists" to "[]")
        val both = Store.combine(account, device, device.keys, first = true)
        assertEquals("""[{"id":"a","name":"Mine","songs":[{"name":"x","added":"by a newer site"}]},{"id":"b","name":"Phone","songs":[]}]""", both["trackerPlaylists"])
        assertEquals("1", both["trackerHideEmoji"])
        assertEquals("[]", both["trackerMixArtists"])
        assertEquals("""{"feat":false}""", both["trackerTitleParts"])
    }

    @Test fun deletedStaysDeletedAndChangesOnBothSidesAreKept() {
        fun one(id: String, songs: Int = 0) = """{"id":"$id","name":"$id","songs":[${List(songs) { "{\"name\":\"$it\"}" }.joinToString(",")}]}"""
        fun all(vararg lists: String) = lists.joinToString(",", "[", "]")
        val before = all(one("a"), one("b"), one("c"), one("d"), one("e"))
        // here: b deleted, c changed, d deleted, n new. elsewhere: a changed, d changed, e deleted, z new
        val here = all(one("a"), one("c", 1), one("e"), one("n")); val there = all(one("a", 2), one("b"), one("c"), one("d", 3), one("z"))
        assertEquals(all(one("a", 2), one("c", 1), one("n"), one("d", 3), one("z")), Store.bothChanges(here, there, before))
        val gone = Store.combine(mapOf("trackerPlaylists" to all(one("a"))), mapOf("trackerPlaylists" to "[]"), setOf("trackerPlaylists"), first = false, mapOf("trackerPlaylists" to all(one("a"))))
        assertEquals("[]", gone["trackerPlaylists"])
    }

    @Test fun playlistsMadeOfflineAndElsewhereAreBothKept() {
        val device = mapOf("trackerPlaylists" to """[{"id":"a","name":"Mine","songs":[]},{"id":"b","name":"Offline","songs":[]}]""")
        val elsewhere = mapOf("trackerPlaylists" to """[{"id":"a","name":"Mine","songs":[]},{"id":"z","name":"On the site","songs":[]}]""")
        val both = Store.combine(elsewhere, device, setOf("trackerPlaylists"), first = false)
        assertEquals("""[{"id":"a","name":"Mine","songs":[]},{"id":"b","name":"Offline","songs":[]},{"id":"z","name":"On the site","songs":[]}]""", both["trackerPlaylists"])
    }
}
