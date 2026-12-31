package app.trackerplayer.core

import kotlinx.serialization.json.*
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/** Customize must follow the site's rules (tools/design.mjs saves its answers). */
class DesignTest {
    private val answers = Json.parseToJsonElement(File("../../fixtures/design.json").readText()).jsonObject
    private fun JsonObject.text(key: String) = getValue(key).jsonPrimitive.content

    @Test fun colors() = answers.getValue("colors").jsonArray.map { it.jsonObject }.forEach { one ->
        fun set(key: String) = one.getValue(key).jsonObject.let { DesignColors(it.text("accent"), it.text("bg"), it.text("text"), it.text("panel")) }
        val from = set("from")
        assertEquals(set("to"), readable(from))
        assertEquals(one.text("ink"), inkOn(from.accent))
        assertEquals(one.text("blend"), blend(from.accent, from.bg, .35))
    }

    /** 12 and 12.0 are the same, and so are a missing value and null. */
    private fun JsonElement.plain(): Any? = when (this) {
        is JsonObject -> filterValues { it !is JsonNull }.mapValues { it.value.plain() }
        is JsonArray -> map { it.plain() }
        is JsonPrimitive -> if (isString) content else booleanOrNull ?: doubleOrNull
    }
    @Test fun saved() = answers.getValue("states").jsonArray.map { it.jsonObject }.forEachIndexed { i, one ->
        val mine = Design.shared.clean(one["from"])
        assertEquals("$i", one.getValue("to").plain(), mine.toJson().plain())
        assertEquals("read back $i", mine, Design.shared.clean(Json.parseToJsonElement(mine.toJson().toString())))
    }

    /** Every design here against every one in the account, with the answers of the site's own sync. */
    @Test fun meetings() {
        val all = Json.parseToJsonElement(File("../../fixtures/design-sync.json").readText()).jsonObject
        val designs = all.getValue("designs").jsonArray
        val now = all.getValue("now").jsonPrimitive.long
        val device = DesignLyrics.read(all.getValue("device").jsonObject)
        val cases = all.getValue("cases").jsonArray.map { it.jsonObject }
        assertTrue(cases.size > 300)
        cases.forEachIndexed { i, one ->
            val said = one.getValue("reply").jsonObject
            val there = said["there"]?.let { designs[it.jsonPrimitive.int].jsonObject }
            val reply = DesignReply.read(JsonObject(said + (if (there == null) emptyMap() else mapOf("design" to JsonObject(there + (said["lyrics"]?.let { mapOf("lyrics" to it) } ?: emptyMap()))))))!!
            val mine = meet(Design.shared.clean(designs[one.getValue("state").jsonPrimitive.int]), DesignSync.read(all.getValue("syncs").jsonArray[one.getValue("sync").jsonPrimitive.int]), all.text("user"), one.getValue("own").jsonPrimitive.boolean, reply, now)
            val lyrics = DesignLyrics(mine.lyrics?.cover ?: device.cover, mine.lyrics?.size ?: device.size, mine.lyrics?.shimmer ?: device.shimmer, mine.lyrics?.sparks ?: device.sparks)
            val to = one.getValue("to").jsonObject
            assertEquals("state $i", to.getValue("state").plain(), mine.state.toJson().plain())
            assertEquals("sync $i", DesignSync.read(to["sync"]), mine.sync)
            assertEquals("lyrics $i", DesignLyrics.read(to.getValue("lyrics").jsonObject), lyrics)
            assertEquals("send $i", to.getValue("send").jsonPrimitive.boolean, mine.send)
            val kept = Json.parseToJsonElement(designFile(mine.state, mine.sync).toString()).jsonObject
            assertEquals("kept $i", mine.sync, DesignSync.read(kept["sync"]))
            assertEquals("kept $i", mine.state, Design.shared.clean(kept))
            assertEquals("upload $i", mine.state, Design.shared.clean(uploadOf(uploaded(mine.state, lyrics), mine.sync, now)["design"]))
        }
    }

    @Test fun sent() {
        val state = DesignState(mine = listOf(DesignSet(Design.shared.themes[1])))
        val at = DesignSync("a", 4, 50, listOf("x"))
        val done = DesignSync("a", 5, 0, listOf(Design.shared.themes[1].id))
        assertEquals(done, at.sent(state, at, 5))
        assertEquals(done.copy(changed = 60), at.copy(changed = 60).sent(state, at, 5))
        assertEquals(DesignSync(), DesignSync.read(null)) // a design saved before there was a sync
    }

    @Test fun everyButtonHasADrawing() = Design.shared.themes.forEach { theme ->
        Design.shared.slots.forEach { slot ->
            val base = Design.shared.base(slot.id, null, theme)
            assertTrue("${theme.id} ${slot.id}", base.t == "style" || Design.shared.shape(base.v!!) != null)
        }
    }
}
