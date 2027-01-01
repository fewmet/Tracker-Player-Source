package app.trackerplayer.core

import kotlinx.serialization.json.*
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow

// Customize: the same rules and the same saved form as the site's customize.js.

class Drawing(val d: String, val fill: Boolean, val stroke: Double, val round: Boolean, val joined: Boolean, val even: Boolean, val m: List<Double>?)
class Named(val id: String, val name: String)
class Figure(val id: String, val name: String, val shapes: List<Drawing>)
class Skip(val id: String, val name: String, val back: String, val next: String)
class Slot(val id: String, val label: String, val group: String, val tone: String, val pair: String, val button: Boolean, val off: Boolean, val size: Double, val shapes: List<Drawing>)

data class DesignColors(val accent: String, val bg: String, val text: String, val panel: String)
data class DesignLook(
    val id: String = "tracker", val name: String = "Match tracker", val colors: DesignColors? = null, val font: String = "default",
    val icons: String = "default", val shape: String = "circle", val corners: Double = 12.0, val pack: String? = null, val skip: String? = null,
)
/** What an icon is drawn from: one of the styles, a shape, a picture (a data: address), or nothing. */
data class DesignBase(val t: String, val v: String? = null)
data class DesignSlot(val base: DesignBase? = null, val ink: String? = null, val color: String? = null, val bg: String? = null, val fill: Boolean = false, val size: Double = 1.0) {
    val isEmpty get() = this == DesignSlot()
}
data class DesignPicture(val src: String, val dim: Double)
data class DesignSet(val look: DesignLook = DesignLook(), val slots: Map<String, DesignSlot> = emptyMap(), val bg: DesignPicture? = null)
data class DesignState(val set: DesignSet = DesignSet(), val mine: List<DesignSet> = emptyList()) {
    fun toJson() = JsonObject(mapOf("v" to JsonPrimitive(1)) + set.toJson() + ("mine" to JsonArray(mine.map { it.toJson() })))
}

private fun DesignSet.toJson() = buildJsonObject {
    putJsonObject("look") {
        put("id", look.id); put("name", look.name)
        look.colors?.let { c -> putJsonObject("colors") { put("accent", c.accent); put("bg", c.bg); put("text", c.text); put("panel", c.panel) } }
        put("font", look.font); put("icons", look.icons); put("shape", look.shape); put("corners", look.corners)
        look.pack?.let { put("pack", it) }; look.skip?.let { put("skip", it) }
    }
    putJsonObject("slots") {
        slots.forEach { (id, slot) -> putJsonObject(id) {
            slot.base?.let { base -> putJsonObject("base") { put("t", base.t); base.v?.let { put("v", it) } } }
            slot.ink?.let { put("ink", it) }; slot.color?.let { put("color", it) }; slot.bg?.let { put("bg", it) }
            if (slot.fill) put("fill", true)
            if (slot.size != 1.0) put("size", slot.size)
        } }
    }
    bg?.let { putJsonObject("bg") { put("src", it.src); put("dim", it.dim) } }
}

class Design(raw: JsonObject) {
    private fun JsonObject.text(key: String) = (get(key) as? JsonPrimitive)?.takeIf { it.isString }?.content
    private fun JsonObject.number(key: String) = (get(key) as? JsonPrimitive)?.takeIf { !it.isString }?.doubleOrNull
    private fun JsonObject.yes(key: String) = (get(key) as? JsonPrimitive)?.takeIf { !it.isString }?.booleanOrNull == true
    private fun JsonObject.all(key: String) = (get(key) as? JsonArray).orEmpty().map { it.jsonObject }
    private fun JsonObject.named(key: String) = all(key).map { Named(it.text("id")!!, it.text("name")!!) }
    private fun JsonObject.drawings() = all("shapes").map { one -> Drawing(one.text("d")!!, one.yes("fill"), one.number("stroke") ?: 0.0, one.yes("round"), one.yes("joined"), one.yes("even"), (one["m"] as? JsonArray)?.map { it.jsonPrimitive.double }) }

    val groups = raw.named("groups")
    val styles = raw.named("styles")
    val fonts = raw.named("fonts")
    val buttons = raw.named("buttons")
    val slots = raw.all("slots").map { Slot(it.text("id")!!, it.text("label")!!, it.text("group")!!, it.text("tone")!!, it.text("pair")!!, it.yes("button"), it.yes("off"), it.number("size")!!, it.drawings()) }
    val shapes = raw.all("shapes").map { Figure(it.text("id")!!, it.text("name")!!, it.drawings()) }
    val rings = raw.getValue("rings").jsonObject.mapValues { it.value.jsonPrimitive.content }
    val bell = raw.text("bell")!!
    val packs = raw.getValue("packs").jsonObject.mapValues { pack -> pack.value.jsonObject.mapValues { it.value.jsonPrimitive.content } }
    val skips = raw.all("skips").map { Skip(it.text("id")!!, it.text("name")!!, it.text("back")!!, it.text("next")!!) }
    val metal = raw.text("metal")!!
    val themes = raw.all("themes").map(::cleanLook)
    private val slotById = slots.associateBy { it.id }
    private val shapeById = shapes.associateBy { it.id }
    fun slot(id: String) = slotById.getValue(id)
    fun shape(id: String) = shapeById[id]

    /** What a button is drawn from: the listener's own choice, or the theme's. */
    fun base(slot: String, conf: DesignSlot?, look: DesignLook): DesignBase {
        conf?.base?.let { return it }
        look.pack?.let { pack ->
            val skip = skips.firstOrNull { it.id == look.skip }
            val shape = when {
                slot == "previous" -> skip?.back
                slot == "next" -> skip?.next
                slot == "knob" && look.skip == "tonka" -> "gem"
                else -> packs[pack]?.get(slot)
            }
            if (!shape.isNullOrEmpty()) return DesignBase("shape", shape)
        }
        return DesignBase("style", if (slot == "knob" || look.icons in SHRINKING && slot !in ROOMY) "default" else look.icons)
    }

    // ---- reading what was saved, dropping whatever is not known or not safe
    fun clean(raw: JsonElement?): DesignState {
        if (raw !is JsonObject || raw.number("v") != 1.0) return DesignState()
        return DesignState(cleanSet(raw), (raw["mine"] as? JsonArray).orEmpty().map { cleanSet(it as? JsonObject ?: JsonObject(emptyMap())) })
    }
    private fun JsonObject.within(key: String, low: Double, high: Double, other: Double) = number(key)?.coerceIn(low, high) ?: other
    private fun cleanSet(raw: JsonObject): DesignSet {
        val saved = raw["slots"] as? JsonObject
        val bg = raw["bg"] as? JsonObject
        return DesignSet(
            cleanLook(raw["look"] as? JsonObject ?: JsonObject(emptyMap())),
            slots.mapNotNull { slot -> cleanSlot(saved?.get(slot.id) as? JsonObject).takeIf { !it.isEmpty }?.let { slot.id to it } }.toMap(),
            picture(bg?.text("src"))?.let { DesignPicture(it, bg!!.within("dim", 0.0, 0.95, 0.6)) },
        )
    }
    private fun cleanSlot(raw: JsonObject?): DesignSlot {
        if (raw == null) return DesignSlot()
        val base = (raw["base"] as? JsonObject)?.let { base ->
            val v = base.text("v").orEmpty()
            when (val t = base.text("t")) {
                "blank" -> DesignBase("blank")
                "img" -> picture(v)?.let { DesignBase(t, it) }
                "shape" -> v.takeIf { shapes.any { shape -> shape.id == v } }?.let { DesignBase(t, it) }
                "style" -> v.takeIf { styles.any { style -> style.id == v } }?.let { DesignBase(t, it) }
                else -> null
            }
        }
        return DesignSlot(base, picture(raw.text("ink")), color(raw.text("color")), color(raw.text("bg")), raw.yes("fill"), raw.within("size", 0.5, 1.8, 1.0))
    }
    private fun cleanLook(raw: JsonObject): DesignLook {
        fun known(key: String, list: List<Named>, other: String) = raw.text(key)?.takeIf { id -> list.any { it.id == id } } ?: other
        val colors = (raw["colors"] as? JsonObject)?.let { set ->
            val (accent, bg, text, panel) = listOf("accent", "bg", "text", "panel").map { color(set.text(it)) }
            if (accent != null && bg != null && text != null && panel != null) DesignColors(accent, bg, text, panel) else null
        }
        val pack = raw.text("pack")?.takeIf { it in packs }
        return DesignLook(
            (raw.text("id")?.ifEmpty { null } ?: "tracker").take(60), (raw.text("name")?.ifEmpty { null } ?: "Theme").take(60), colors,
            known("font", fonts, "default"), known("icons", styles, "default"), known("shape", buttons, "circle"), raw.within("corners", 0.0, 50.0, 12.0),
            pack, pack?.let { raw.text("skip")?.takeIf { id -> skips.any { it.id == id } } ?: "tonka" },
        )
    }
    private fun color(value: String?) = value?.takeIf(COLOR::matches)
    private fun picture(value: String?): String? {
        val start = value?.let { PICTURE.find(it)?.range?.last?.plus(1) } ?: return null
        return value.takeIf { it.length > start && (start until it.length).all { i -> val c = it[i]; c in '0'..'9' || c in 'a'..'z' || c in 'A'..'Z' || c == '+' || c == '/' || c == '=' } }
    }

    companion object {
        // ring, disc and tile shrink the icon, so a theme only uses them where there is room to read it
        private val ROOMY = setOf("previous", "next", "shuffle", "loop", "lyrics", "queue", "volume", "muted")
        private val SHRINKING = setOf("ring", "disc", "tile")
        private val COLOR = Regex("#[0-9a-fA-F]{6}")
        private val PICTURE = Regex("^data:image/(png|jpeg|webp|gif);base64,")
        val shared by lazy { Design(Json.parseToJsonElement(Design::class.java.getResourceAsStream("/design.json")!!.bufferedReader().use { it.readText() }).jsonObject) }
    }
}

// ---- colours, as #rrggbb
fun rgb(hex: String) = hex.drop(1).toInt(16).let { listOf((it shr 16 and 255).toDouble(), (it shr 8 and 255).toDouble(), (it and 255).toDouble()) }
/** Rounds halves up, as the site does. */
fun hex(parts: List<Double>) = "#" + parts.joinToString("") { floor(it + .5).toInt().toString(16).padStart(2, '0') }
fun blend(from: String, to: String, amount: Double) = hex(rgb(from).zip(rgb(to)) { a, b -> a + (b - a) * amount })
private fun brightness(hex: String): Double {
    val (r, g, b) = rgb(hex).map { if (it / 255 <= .03928) it / 255 / 12.92 else ((it / 255 + .055) / 1.055).pow(2.4) }
    return .2126 * r + .7152 * g + .0722 * b
}
private fun contrast(a: String, b: String): Double { val x = brightness(a); val y = brightness(b); return (max(x, y) + .05) / (min(x, y) + .05) }
fun inkOn(hex: String) = if (contrast(hex, "#0a0a0a") > contrast(hex, "#ffffff")) "#0a0a0a" else "#ffffff"
/** The pages are built dark, so colours that would make them unreadable are pulled back. */
fun readable(picked: DesignColors): DesignColors {
    fun pull(from: String, to: String, amount: Double, bad: (String) -> Boolean): String { var color = from; repeat(20) { if (!bad(color)) return color; color = blend(color, to, amount) }; return color }
    val bg = pull(picked.bg, "#000000", .15) { brightness(it) > .06 }
    val panel = pull(picked.panel, "#000000", .15) { brightness(it) > .08 }
    val text = pull(picked.text, "#ffffff", .2) { min(contrast(it, panel), contrast(it, bg)) < 7 }
    return DesignColors(pull(picked.accent, "#ffffff", .12) { min(contrast(it, panel), contrast(it, bg)) < 4.5 }, bg, text, panel)
}
