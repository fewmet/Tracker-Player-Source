package app.trackerplayer.core

import kotlinx.serialization.json.*
import org.junit.Assert.*
import org.junit.Test

class SoundTest {
    @Test fun settingsSurviveAndStayInBounds() {
        assertFalse("nobody has to turn it off", SoundSettings().master || SoundSettings().eq)
        val one = SoundSettings().pull(3, 40.0).copy(style = 5, level = .8, own = listOf(SoundSettings.Preset("Car", List(10) { 1.5 })))
        assertEquals(12.0, one.bars[3], 0.0); assertEquals(one, SoundSettings.of(one.text))
        assertEquals(SoundSettings(), SoundSettings.of("nonsense")); assertEquals(SoundSettings(), SoundSettings.of(null))
        assertEquals("no example to follow", 0, SoundSettings.of("""{"style":8,"level":7,"bars":[1,2]}""").style)
        assertEquals(1.0, SoundSettings.of("""{"level":7}""").level, 0.0)
        assertEquals(26, one.numbers.size); assertEquals(5f, one.numbers[12]); assertEquals(1f, one.numbers[17])
        assertEquals(9, SoundSettings.styles.size); assertTrue(SoundSettings.presets.all { it.bars.size == 10 })
        assertTrue(SoundSettings.enough(130.0, 200.0)); assertFalse(SoundSettings.enough(30.0, 200.0)); assertTrue(SoundSettings.enough(9.0, 12.0))
    }
    @Test fun kindsOfFiles() {
        fun kind(vararg bytes: Int) = audioKind(ByteArray(bytes.size) { bytes[it].toByte() })
        assertEquals("ogg", audioKind("OggS....".toByteArray())); assertEquals("m4a", audioKind(byteArrayOf(0, 0, 0, 32) + "ftypM4A ".toByteArray())); assertEquals("mp3", kind(0xFF, 0xFB, 0x90, 0)); assertEquals("aac", kind(0xFF, 0xF1, 0x50))
        assertNull(audioKind("<!DOCTYPE html>".toByteArray())); assertNull(audioKind("{\"error\"".toByteArray())); assertNull(kind()); assertNull(kind(0xFF))
    }
    @Test fun withoutAConnectionOnlyWhatIsHerePlays() {
        val songs = (0..5).map { Song(buildJsonObject { put("name", "s$it"); put("era", "e"); put("link", "/stream/$it") }) }
        val played = mutableListOf<String>()
        var offline = false
        val queue = PlayQueue { played += it.name }
        queue.here = { !offline || it.name in listOf("s1", "s4") }
        queue.setSongs(songs, ShowRules()); queue.playPlaylist("p", "p", songs, songs[0], false)
        offline = true; queue.hereChanged()
        assertEquals("s1", queue.upNext?.name)
        repeat(3) { assertTrue(queue.next()) }
        assertEquals(listOf("s0", "s1", "s4"), played.take(3)); assertTrue(played[3] in listOf("s1", "s4"))
        offline = false; queue.hereChanged(); assertEquals(listOf("s2", "s3", "s5"), queue.items.map { it.song.name }) // what was queued is still there
    }
}
