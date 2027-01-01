package app.trackerplayer

import android.graphics.BitmapFactory
import android.util.AtomicFile
import android.util.Base64
import android.util.LruCache
import androidx.compose.animation.core.*
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.*
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.*
import androidx.compose.ui.geometry.*
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.drawscope.*
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.*
import androidx.compose.ui.unit.*
import app.trackerplayer.core.*
import kotlinx.coroutines.*
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.longOrNull
import java.io.File
import java.io.FileNotFoundException
import java.io.IOException
import kotlin.math.max
import kotlin.math.min

/** What the listener made of the app's look: on this device, and in the account when somebody is logged in. */
class Designer(folder: File, private val scope: CoroutineScope) {
    private val file = AtomicFile(File(folder, "design.json"))
    /** Off when the saved design could not be read, so that it is not written over. */
    private var keeps = true
    private var saving: Job? = null
    private var sync = DesignSync()
    /** How often a design from the account came in the place of the one here. */
    private var swaps = 0
    /** Why the account does not have this design. */
    var problem by mutableStateOf<String?>(null); private set
    var state by mutableStateOf(DesignState()); private set
    /** The part of the app whose buttons carry pencils now. */
    var pencils by mutableStateOf<String?>(null)
    /** The button being changed. */
    var editing by mutableStateOf<Slot?>(null)
    var picking by mutableStateOf<ColorAsk?>(null)
    /** Where the icons that can be changed are on screen, for the pencils. */
    val spots = mutableStateMapOf<Any, Pair<String, Rect>>()

    init {
        try {
            val text = file.readFully().decodeToString()
            try {
                val raw = Json.parseToJsonElement(text)
                state = Design.shared.clean(raw)
                sync = DesignSync.read((raw as? JsonObject)?.get("sync"))
            }
            catch (err: IllegalArgumentException) { keeps = file.baseFile.renameTo(File(folder, "design-damaged-${System.currentTimeMillis()}.json")) }
        } catch (err: FileNotFoundException) { } catch (err: IOException) { keeps = false }
    }

    /** Changes what is on screen now and saves it a moment later, so a finger on a slider does not write a file at every step. */
    fun edit(change: (DesignState) -> DesignState) {
        state = change(state)
        val now = System.currentTimeMillis()
        sync = sync.copy(changed = if (now == sync.changed) now + 1 else now)
        saving?.cancel()
        saving = scope.launch { delay(400); withContext(Dispatchers.IO + NonCancellable) { write() } }
        followSoon()
    }
    fun change(message: String, change: (DesignState) -> DesignState) {
        val before = state
        val turn = swaps
        edit(change)
        // not over a design that came from the account since then: its saved themes would count as deleted
        model.say(message, "Undo") { if (swaps == turn) edit { before } }
    }
    fun look(change: (DesignLook) -> DesignLook) = edit { it.copy(set = it.set.copy(look = change(it.set.look))) }
    /** Called when the app is left: a change made just before is written at once. */
    fun save() { if (saving?.isActive == true) { saving?.cancel(); write() } }
    private fun write(next: Pair<DesignState, DesignSync>? = null): Boolean = synchronized(file) {
        if (!keeps) { scope.launch { model.say("Couldn't save your design: the old one can't be read.") }; return@synchronized false }
        val bytes = (next ?: (state to sync)).let { (state, sync) -> designFile(state, sync).toString().toByteArray() }
        try {
            val out = file.startWrite()
            try { out.write(bytes); file.finishWrite(out) } catch (err: IOException) { file.failWrite(out); throw err }
            true
        } catch (err: IOException) { scope.launch { model.say("Couldn't save your design. Is the storage full?") }; false }
    }

    // ---- the account ----
    private var soon: Job? = null
    private val oneFollow = Mutex()
    /** The design is never swapped under somebody's pencil, or while a slider still moves. */
    private val busy get() = saving?.isActive == true || pencils != null || editing != null || picking != null
    private fun followSoon(wait: Long = 1500) {
        if (model.username == null) return
        soon?.cancel()
        soon = scope.launch { delay(wait); withContext(NonCancellable) { follow() } }
    }
    /** Brings this device and the account to the same design (core/DesignSync). One at a time. */
    suspend fun follow() = oneFollow.withLock { for (turn in 1..3) if (!followOnce()) break }
    /** True when another device was faster and it has to be done again. Nothing is ever sent when reading failed. */
    private suspend fun followOnce(): Boolean {
        if (!keeps) return false
        val user = model.account() ?: return false
        if (busy) { followSoon(4000); return false }
        val reply = model.site.send("/api/me/design" + if (sync.user == user && sync.rev > 0) "?rev=${sync.rev}" else "")
        if (!reply.ok) return false
        val theirs = withContext(Dispatchers.Default) { DesignReply.read(reply.json) } ?: return false
        if (model.account() != user) return false
        if (busy) { followSoon(4000); return false }
        val before = state to sync
        val met = meet(state, sync, user, model.hasLyricsLook, theirs, System.currentTimeMillis())
        if (met.state != state || met.sync != sync) {
            // saved first: if that fails, this device goes on with what it had
            if (!withContext(Dispatchers.IO) { write(met.state to met.sync) }) return false
            // something was changed here meanwhile: that is saved with the old sync, and goes first next time
            if (sync != before.second) { withContext(Dispatchers.IO) { write() }; followSoon(); return false }
            if (met.state != state) { swaps++; state = met.state }
            sync = met.sync
        }
        met.lyrics?.let(model::follow)
        if (!met.send) { problem = null; return false }

        val sent = state
        val at = sync
        val lyrics = model.designLyrics
        val (body, size) = withContext(Dispatchers.Default) { uploaded(sent, lyrics).let { uploadOf(it, at, System.currentTimeMillis()) to it.toString().toByteArray().size } }
        if (model.account() != user) return false
        val answer = if (size > DESIGN_LIMIT) Reply(413, "") else model.site.send("/api/me/design", body, "PUT")
        if (answer.status == 413) {
            if (problem == null) model.say(tooBig(size))
            problem = tooBig(size)
            return false
        }
        problem = null
        if (answer.status == 409) return true
        if (!answer.ok || sync.user != at.user) return false
        sync = sync.sent(sent, at, (answer.json["rev"] as? JsonPrimitive)?.longOrNull ?: (at.rev + 1))
        withContext(Dispatchers.IO) { write() }
        return false
    }

    val look get() = state.set.look
    fun conf(slot: String) = state.set.slots[slot]
    fun base(slot: String) = Design.shared.base(slot, conf(slot), look)
    /** The colour of a button's ground, when the listener chose one. */
    fun ground(slot: String) = conf(slot)?.bg?.let(::paint)
    fun ink(slot: String) = conf(slot)?.let { conf -> conf.color ?: if (conf.fill) null else conf.bg?.let(::inkOn) }?.let(::paint)
    /** A picture that fills the whole button, in place of its icon. */
    fun filling(slot: String) = conf(slot)?.let { it.fill && Design.shared.slot(slot).button && (it.base?.t == "img" || it.ink != null) } == true
    /** As the site's own lists of fonts come out on Android, which has no rounded one. */
    val font get() = fontOf(look.font)
    fun fontOf(name: String): FontFamily? = when (name) { "serif" -> FontFamily.Serif; "mono" -> FontFamily.Monospace; "narrow" -> NARROW; else -> null }
}
private val NARROW = FontFamily(listOf(400, 500, 600, 700, 800).map { Font(DeviceFontFamilyName("sans-serif-condensed"), FontWeight(it)) })
lateinit var design: Designer

fun paint(hex: String) = Color(0xFF000000 or hex.drop(1).toLong(16))
val Color.hex get() = hex(listOf(red, green, blue).map { it.toDouble() * 255 })

/** Paths and pictures that were read once. Only used while drawing. */
object Drawings {
    private val paths = HashMap<String, Path>()
    private val pictures = object : LruCache<String, ImageBitmap>(48 shl 20) { override fun sizeOf(key: String, value: ImageBitmap) = value.width * value.height * 4 }
    fun path(d: String, even: Boolean = false) = paths.getOrPut(if (even) "e$d" else d) { PathParser().parsePathString(d).toPath().apply { fillType = if (even) PathFillType.EvenOdd else PathFillType.NonZero } }
    /** From a data: address, or from the bare letters of one. */
    fun picture(text: String): ImageBitmap? = pictures[text] ?: runCatching { Base64.decode(text.substringAfter(','), Base64.DEFAULT) }.getOrNull()?.let { BitmapFactory.decodeByteArray(it, 0, it.size) }?.asImageBitmap()?.also { pictures.put(text, it) }
    val metal by lazy { picture(Design.shared.metal) }
}

/** An icon from what the site's Customize knows: a style of the usual icon, a shape, a picture, and what was drawn on top. */
fun DrawScope.drawn(slot: Slot, base: DesignBase, ink: String?, color: Color) {
    val style = if (base.t == "style") base.v ?: "default" else "default"
    val shapes = when (base.t) { "style" -> slot.shapes; "shape" -> Design.shared.shape(base.v ?: "")?.shapes.orEmpty(); else -> emptyList() }
    val box = (if (base.t == "style") slot.size else 24.0).toFloat()
    val side = min(size.width, size.height)
    val inside = style == "ring" || style == "disc" || style == "tile"
    // the usual drawing in another weight, as customize.js does it
    fun DrawScope.icon(color: Color, mode: BlendMode) = withTransform({
        if (inside) { translate(5.3f, 5.3f); scale(.56f, .56f, Offset.Zero) }
        scale(24 / box, 24 / box, Offset.Zero)
    }) {
        val solid = shapes.all { it.fill }
        val unit = box / 24
        shapes.forEach { one ->
            val path = Drawings.path(one.d, one.even)
            val hollow = style == "outline" || style == "thin" && solid
            val wide = when (style) { "bold" -> if (solid || one.stroke > 0) 3.2f * unit else 0f; "thin" -> if (solid || one.stroke > 0) unit else 0f; "outline" -> 1.8f * unit; else -> one.stroke.toFloat() }
            withTransform({ one.m?.map { it.toFloat() }?.let { m -> transform(Matrix().apply { this[0, 0] = m[0]; this[0, 1] = m[1]; this[1, 0] = m[2]; this[1, 1] = m[3]; this[3, 0] = m[4]; this[3, 1] = m[5] }) } }) {
                if (one.fill && !hollow) drawPath(path, color, blendMode = mode)
                if (wide > 0) { val soft = solid && style != "default" || hollow; drawPath(path, color, style = Stroke(wide, cap = if (one.round || soft) StrokeCap.Round else StrokeCap.Butt, join = if (one.joined || soft) StrokeJoin.Round else StrokeJoin.Miter), blendMode = mode) }
            }
        }
    }
    withTransform({ translate((size.width - side) / 2, (size.height - side) / 2); scale(side / 24, side / 24, Offset.Zero) }) {
        when (style) {
            "ring" -> { drawCircle(color, 10.8f, Offset(12f, 12f), style = Stroke(1.7f)); icon(color, BlendMode.SrcOver) }
            "disc", "tile" -> {
                drawContext.canvas.saveLayer(Rect(0f, 0f, 24f, 24f), Paint())
                if (style == "disc") drawCircle(color, 12f, Offset(12f, 12f)) else drawRoundRect(color, Offset.Zero, Size(24f, 24f), CornerRadius(6f))
                icon(Color.Black, BlendMode.DstOut)
                drawContext.canvas.restore()
            }
            else -> icon(color, BlendMode.SrcOver)
        }
    }
    listOfNotNull(base.v.takeIf { base.t == "img" }, ink).mapNotNull(Drawings::picture).forEach { picture ->
        val fit = side / max(picture.width, picture.height)
        val wide = picture.width * fit; val high = picture.height * fit
        drawImage(picture, dstOffset = IntOffset(((size.width - wide) / 2).toInt(), ((size.height - high) / 2).toInt()), dstSize = IntSize(wide.toInt(), high.toInt()), filterQuality = FilterQuality.Medium)
    }
}
@Composable fun Drawn(slot: Slot, base: DesignBase, ink: String?, color: Color, modifier: Modifier = Modifier) = Canvas(modifier) { drawn(slot, base, ink, color) }

/** Tells the pencils where this button is, for as long as they are out. */
fun Modifier.spot(slot: String) = composed {
    if (design.pencils == null) return@composed Modifier
    val me = remember { Any() }
    DisposableEffect(me) { onDispose { design.spots.remove(me) } }
    onGloballyPositioned { design.spots[me] = slot to it.boundsInWindow() }
}

/** The drawings that belong to one button only; the others say which button they are on. */
private val SLOTS = mapOf(R.drawable.i_back_song to "previous", R.drawable.i_next_song to "next", R.drawable.i_play to "play", R.drawable.i_pause to "pause", R.drawable.i_shuffle to "shuffle", R.drawable.i_loop to "loop", R.drawable.i_lyrics to "lyrics", R.drawable.i_queue to "queue",
    R.drawable.i_more to "more", R.drawable.i_settings to "settings", R.drawable.i_pick to "switch", R.drawable.i_eras to "eras", R.drawable.i_search to "search", R.drawable.i_library to "library", R.drawable.i_recent to "history", R.drawable.i_trophy to "leaderboard",
    R.drawable.i_plus to "newplaylist", R.drawable.i_info to "actInfo", R.drawable.i_add_to_playlist to "actPlaylist", R.drawable.i_link to "actLink", R.drawable.i_scrobble to "actScrobble", R.drawable.i_save to "actDownload", R.drawable.i_open_out to "actExternal",
    R.drawable.i_tracker to "actTracker", R.drawable.i_play_next to "actNext", R.drawable.i_to_queue to "actQueue", R.drawable.i_delete to "actRemove", R.drawable.i_close to "close", R.drawable.i_back to "back", R.drawable.i_clear to "clear", R.drawable.i_forward to "arrow", R.drawable.i_down to "dropdown")
fun slotOf(icon: Int) = SLOTS[icon]

/** The icon of a button as the listener or the theme wants it; [usual] draws the site's own. [off] fades a picture, which can't change its colour. */
@Composable fun SlotIcon(slot: String, size: Dp, tint: Color, label: String?, off: Boolean = false, usual: @Composable (Modifier, Color) -> Unit) {
    val conf = design.conf(slot)
    val base = design.base(slot)
    val color = design.ink(slot) ?: tint
    val big = (conf?.size ?: 1.0).toFloat()
    val place = Modifier.spot(slot).size(size).graphicsLayer { scaleX = big; scaleY = big }
    val told = if (label == null) place else place.semantics { contentDescription = label }
    when {
        design.filling(slot) -> Box(told)
        base == DesignBase("style", "default") && conf?.ink == null -> usual(place, color)
        else -> Drawn(Design.shared.slot(slot), base, conf?.ink, color, if (off && (base.t == "img" || conf?.ink != null)) told.alpha(.5f) else told)
    }
}

/** The ground the listener chose for a button, or a picture that fills it. */
@Composable fun Modifier.grounded(slot: String?, usual: Color, shape: Shape): Modifier {
    if (slot == null || !design.filling(slot)) return background(slot?.let(design::ground) ?: usual, shape)
    val what = Design.shared.slot(slot); val base = design.base(slot); val ink = design.conf(slot)?.ink
    return clip(shape).drawBehind { drawn(what, base, ink, Color.White) }
}

@Composable fun animationsOff(): Boolean {
    val context = LocalContext.current
    return remember { android.provider.Settings.Global.getFloat(context.contentResolver, android.provider.Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f }
}

/** A form cut from the text colour, or from metal with the Yeat theme. Without a path it is a disc. */
private fun DrawScope.cut(path: String?, hole: Float, text: Color, metal: ImageBitmap?) {
    val outline = path?.let { Drawings.path(it, true) } ?: Path().apply { addOval(Rect(0f, 0f, 24f, 24f)) }
    val by = size.width / 24
    scale(by, by, Offset.Zero) {
        if (metal == null) {
            val inner = Path().apply { if (hole > 0) addOval(Rect(12 - hole, 12 - hole, 12 + hole, 12 + hole)) }
            clipPath(inner, ClipOp.Difference) { drawPath(outline, text) }
        } else clipPath(outline) {
            val inner = Path().apply { if (hole > 0) addOval(Rect(12 - hole, 12 - hole, 12 + hole, 12 + hole)) }
            clipPath(inner, ClipOp.Difference) { drawImage(metal, dstSize = IntSize(24, 24), filterQuality = FilterQuality.High) }
        }
    }
}

/** The big round button. A theme can give it another form, or a ring that turns while a song plays, or make it a bell that rings. [small] is the one of the small player: no room to grow, and no ground unless a ring or bell gives it one. */
@Composable fun PlayFace(size: Dp, drawing: Dp, small: Boolean = false) {
    val look = look
    val kind = design.look.shape
    val ring = Design.shared.rings[kind]
    val bell = kind == "bell"
    val bare = kind == "none" || small && ring == null && !bell
    val playing = model.playing
    val slot = if (playing) "pause" else "play"
    val still = animationsOff()
    val metal = if (design.look.pack != null) Drawings.metal else null
    var turned by remember { mutableFloatStateOf(0f) }
    LaunchedEffect(playing, ring != null, still) {
        if (!playing || ring == null || still) return@LaunchedEffect
        var last = withFrameNanos { it }
        while (true) withFrameNanos { turned = (turned + (it - last) / 14e9f * 360) % 360; last = it }
    }
    val swing = remember { Animatable(0f) }
    var before by remember { mutableStateOf(playing) }
    LaunchedEffect(playing, bell) {
        val began = playing && !before; before = playing
        if (began && bell && !still) swing.animateTo(0f, keyframes { durationMillis = 900; 14f at 135; -11f at 315; 7f at 495; -4f at 675 })
    }
    val grow = if (small) 1f else if (ring != null) 1.3f else if (bell) 1.22f else 1f
    val pivot = if (bell) TransformOrigin(.5f, .05f) else TransformOrigin.Center
    Box(Modifier.size(size).graphicsLayer { scaleX = grow; scaleY = grow; rotationZ = swing.value; transformOrigin = pivot }, Alignment.Center) {
        if (ring != null) Canvas(Modifier.matchParentSize()) {
            rotate(turned) { cut(ring, 6.3f, look.text, metal) }
            val edge = this.size.width * .275f
            inset(edge) { cut(null, 0f, look.text, metal) }
        } else if (bell) Canvas(Modifier.matchParentSize()) { cut(Design.shared.bell, 0f, look.text, metal) }
        else if (!bare || design.ground(slot) != null || design.filling(slot)) {
            val shape = when (kind) { "rounded" -> RoundedCornerShape(30); "square" -> RectangleShape; "leaf" -> RoundedCornerShape(50, 12, 50, 12); else -> CircleShape }
            Box(Modifier.matchParentSize().then(if (small) Modifier else Modifier.shadow(14.dp, shape)).grounded(slot, look.text, shape))
        }
        val color = if (bare) look.text else look.bg
        val inner = if (ring != null) .58f else if (bell) .8f else 1f
        Box(Modifier.graphicsLayer { scaleX = inner; scaleY = inner }) {
            if (model.waiting) CircularProgressIndicator(Modifier.size(if (small) 22.dp else drawing), color, if (small) 2.5.dp else 3.dp)
            else Pic(if (playing) R.drawable.i_pause else R.drawable.i_play, drawing, color, if (playing) "Pause" else "Play")
        }
    }
}
