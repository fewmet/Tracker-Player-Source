package app.trackerplayer

import android.graphics.Bitmap
import android.graphics.ImageDecoder
import android.net.Uri
import android.util.Base64
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts.PickVisualMedia
import androidx.compose.foundation.*
import androidx.compose.foundation.gestures.*
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.grid.*
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.*
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.*
import androidx.compose.ui.geometry.*
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.drawscope.*
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.*
import app.trackerplayer.core.*
import kotlinx.coroutines.*
import kotlinx.serialization.json.*
import java.io.ByteArrayOutputStream
import kotlin.math.max
import kotlin.math.roundToInt

/** One of everything, for the preview on the Song titles page. */
private val TITLE_SAMPLE = Song(buildJsonObject { put("name", "⭐ Artist - Song [V2] [Demo]\n(feat. Feature) (with Friend) (ref. Writer) (prod. Producer)\n(Other name)") })

/** The site's Customize pages, over the settings. */
@Composable fun CustomizeScreen() {
    val nav = LocalNav.current
    val page = nav.customize ?: "main"
    key(page) {
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).testTag("customize-$page").padding(21.dp, 0.dp, 21.dp, 24.dp), Arrangement.spacedBy(20.dp)) {
            SheetTop(when (page) { "main" -> "Customize"; "titles" -> "Song titles"; else -> "All buttons" }, side = 0.dp, back = (if (page == "main") "Settings" else "Customize") to { nav.customize = if (page == "main") null else "main" }, close = { nav.settings = false })
            when (page) { "titles" -> TitlesPage(); "all" -> ButtonsPage(); else -> MainPage() }
        }
    }
}

@Composable private fun TitlesPage() {
    fun Rows.part(part: TitlePart) = switched(part.label, part.note, model.titles.shown(part.id)) { model.setTitlePart(part.id, it) }
    SetGroup("Preview") { row { Text(songHeading(TITLE_SAMPLE, model.titles), Modifier.fillMaxWidth().padding(vertical = 14.dp), style = type(16, 600)) } }
    SetGroup("Show in the title") {
        TITLE_PARTS.dropLast(1).forEach { part(it) }
        switched("Emoji", "Stars and other markers", !model.titles.hideEmoji) { model.setFlag("trackerHideEmoji", !it) }
    }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Column(Modifier.fillMaxWidth().background(look.surface, RoundedCornerShape(14.dp)).padding(horizontal = 14.dp)) { Rows().apply { part(TITLE_PARTS.last()) }.all.forEach { it() } }
        Foot("Song info always shows the full title and credits.")
    }
}
@Composable private fun ButtonsPage() = Design.shared.groups.forEach { group ->
    Part(group.name) {
        Cells(96.dp, Design.shared.slots.filter { it.group == group.id }) { slot, place ->
            val conf = design.conf(slot.id)
            Column(place.press(onClick = { design.editing = slot }).testTag("slot-${slot.id}").heightIn(min = 92.dp).background(look.surface, RoundedCornerShape(10.dp)).padding(6.dp, 14.dp), Arrangement.spacedBy(9.dp), Alignment.CenterHorizontally) {
                Drawn(slot, design.base(slot.id), conf?.ink, conf?.color?.let(::paint) ?: look.text, Modifier.size(24.dp))
                Text(slot.label, style = type(14), textAlign = TextAlign.Center)
            }
        }
    }
}

@Composable private fun Foot(text: String) = Text(text, Modifier.padding(horizontal = 4.dp), look.dim, style = type(12.5))
@Composable private fun Part(title: String, content: @Composable ColumnScope.() -> Unit) = Column(verticalArrangement = Arrangement.spacedBy(7.dp)) { Capitals(title, Modifier.padding(start = 4.dp)); content() }
/** As many of the same width side by side as there is room for. */
@Composable private fun <T> Cells(least: Dp, all: List<T>, cell: @Composable (T, Modifier) -> Unit) = BoxWithConstraints(Modifier.fillMaxWidth()) {
    val across = ((maxWidth + 10.dp) / (least + 10.dp)).toInt().coerceAtLeast(1)
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        all.chunked(across).forEach { some ->
            Row(Modifier.height(IntrinsicSize.Min), Arrangement.spacedBy(10.dp)) { some.forEach { cell(it, Modifier.weight(1f).fillMaxHeight()) }; repeat(across - some.size) { Spacer(Modifier.weight(1f)) } }
        }
    }
}
@Composable private fun SoftButton(text: String, modifier: Modifier = Modifier, onClick: () -> Unit) = Box(modifier.press(onClick = onClick).height(44.dp).background(look.surfaceHigh, RoundedCornerShape(10.dp)).padding(horizontal = 16.dp), Alignment.Center) { Text(text, style = type(14, 600), maxLines = 1) }

/** A slider like the site's. Only a sideways movement counts, so that the page can be moved with a finger on it. */
@Composable fun Slider(label: String, value: Float, range: ClosedFloatingPointRange<Float>, color: Color, modifier: Modifier = Modifier, change: (Float) -> Unit) {
    val now by rememberUpdatedState(change)
    fun PointerInputScope.at(x: Float) { val knob = 9.dp.toPx(); now(range.start + ((x - knob) / (size.width - knob * 2)).coerceIn(0f, 1f) * (range.endInclusive - range.start)) }
    Canvas(modifier.height(44.dp).semantics { contentDescription = label; progressBarRangeInfo = ProgressBarRangeInfo(value, range); setProgress { now(it.coerceIn(range)); true } }
        .pointerInput(range) { detectTapGestures { at(it.x) } }
        .pointerInput(range) { detectHorizontalDragGestures { move, _ -> move.consume(); at(move.position.x) } }) {
        val knob = 9.dp.toPx(); val x = knob + (size.width - knob * 2) * (value - range.start) / (range.endInclusive - range.start); val y = size.height / 2; val half = 2.dp.toPx()
        drawLine(Color.White.copy(alpha = .2f), Offset(knob, y), Offset(size.width - knob, y), half * 2, StrokeCap.Round)
        drawLine(color, Offset(knob, y), Offset(x, y), half * 2, StrokeCap.Round)
        drawCircle(color, knob, Offset(x, y))
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable private fun MainPage() {
    val nav = LocalNav.current
    val now = design.look
    val own = design.state.mine.indexOfFirst { it.look.id == now.id }
    val photo = photoPicker(1600, false) { src ->
        if (src == null) model.say(NO_PICTURE) else design.change("Background set") { it.copy(set = it.set.copy(bg = DesignPicture(src, it.set.bg?.dim ?: .6))) }
    }
    fun start(area: String) {
        if (area == "options" && model.current == null) { model.say("Play a song first, or use All buttons"); return }
        nav.home(); design.pencils = area
    }
    SetGroup("Buttons") {
        goes("Player", "Tap the pencil above any button to change it", "pencils-player") { start("player") }
        goes("Menu", "Eras, Search, Mix and the rest", "pencils-menu") { start("menu") }
        goes("Song options", "The list behind the three dots", "pencils-options") { start("options") }
        goes("All buttons", "Every icon in one list", "all-buttons") { nav.customize = "all" }
    }
    SetGroup("Text") { goes("Song titles", "Features, producers, version numbers and other names", "song-titles") { nav.customize = "titles" } }
    Part("Themes") {
        val sets = Design.shared.themes.map { it to null } + design.state.mine.map { it.look to it }
        Cells(130.dp, sets) { (theme, mine), place ->
            Tile(theme, place.testTag("theme-${theme.id}")) { design.change("${theme.name} is on") { state -> state.copy(set = mine ?: state.set.copy(look = theme)) } }
        }
    }
    if (now.pack != null) Yeat(now)
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        val accent = look.accent
        val colors = now.colors ?: DesignColors(look.accent.hex, look.bg.hex, look.text.hex, look.sheet.hex)
        SetGroup("Edit this theme") {
            fun swatch(label: String, value: String, set: DesignColors.(String) -> DesignColors) = row {
                Row(Modifier.fillMaxWidth().press { design.picking = ColorAsk(label, value) { new -> design.look { it.copy(colors = (it.colors ?: colors).set(new)) } } }.heightIn(min = 52.dp), verticalAlignment = Alignment.CenterVertically) { RowText(label, null, Modifier.weight(1f)); Swatch(value) }
            }
            swatch("Accent", colors.accent) { copy(accent = it) }; swatch("Background color", colors.bg) { copy(bg = it) }; swatch("Panels", colors.panel) { copy(panel = it) }; swatch("Text", colors.text) { copy(text = it) }
            fun List<Named>.pairs() = map { it.id to it.name }
            picks("Font", now.font, Design.shared.fonts.pairs()) { new -> design.look { it.copy(font = new) } }
            picks("Icon style", now.icons, Design.shared.styles.pairs()) { new -> design.look { it.copy(icons = new) } }
            picks("Play button", now.shape, Design.shared.buttons.pairs()) { new -> design.look { it.copy(shape = new) } }
            range("Artwork corners", now.corners.toFloat(), 0f..50f, accent) { new -> design.look { it.copy(corners = new.roundToInt().toDouble()) } }
        }
        if (now.colors != null && readable(now.colors) != now.colors) Foot("Adjusted a little so everything stays readable.")
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (own >= 0) SoftButton("Save changes") { design.change("Theme updated") { state -> state.copy(mine = state.mine.mapIndexed { i, one -> if (i == own) state.set else one }) } }
            SoftButton("Save as a new theme") {
                nav.ask = Ask("Save theme", "Keeps these colors, your icons and your background picture.", "Save", value = "", hint = "Theme name") { name ->
                    design.change("Theme saved") { state -> val set = state.set.copy(look = state.set.look.copy(id = "mine-${System.currentTimeMillis()}", name = name)); state.copy(set = set, mine = state.mine + set) }
                }
            }
            if (own >= 0) SoftButton("Delete theme") { design.change("Theme deleted") { state -> state.copy(set = state.set.copy(look = state.set.look.copy(id = "custom", name = "Custom")), mine = state.mine.filterIndexed { i, _ -> i != own }) } }
        }
    }
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        val bg = design.state.set.bg
        val accent = look.accent
        if (bg != null) SetGroup("Background picture") { range("Darken", (bg.dim * 100).toFloat(), 0f..95f, accent) { new -> design.edit { it.copy(set = it.set.copy(bg = it.set.bg?.copy(dim = new.roundToInt() / 100.0))) } } }
        else Capitals("Background picture", Modifier.padding(start = 4.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            SoftButton(if (bg == null) "Choose a picture" else "Change picture") { photo() }
            if (bg != null) SoftButton("Remove") { design.change("Background removed") { it.copy(set = it.set.copy(bg = null)) } }
        }
    }
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        SoftButton("Reset to the normal look", Modifier.testTag("reset-look")) { design.change("Back to the normal look. Your saved themes are still here.") { it.copy(set = DesignSet()) } }
        Foot(design.problem ?: if (model.username != null) "Your design follows your account to every device you log in on. Pictures you upload or draw are stored encrypted with it."
            else "Your design is saved in this app only. Nothing you upload or draw leaves your device. Log in to use it on your other devices.")
    }
}
private fun Rows.range(label: String, value: Float, range: ClosedFloatingPointRange<Float>, color: Color, change: (Float) -> Unit) = row {
    Row(Modifier.fillMaxWidth().heightIn(min = 52.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) { RowText(label, null, Modifier.weight(1f)); Slider(label, value, range, color, Modifier.width(170.dp), change) }
}
@Composable private fun Swatch(value: String) = Box(Modifier.size(44.dp, 28.dp).background(paint(value), RoundedCornerShape(6.dp)).border(1.dp, Color.White.copy(alpha = .25f), RoundedCornerShape(6.dp)))

@Composable private fun Tile(theme: DesignLook, modifier: Modifier, onClick: () -> Unit) {
    val shown = theme.colors?.let(::paletteOf) ?: paletteFor(model.artist)
    val on = design.look.id == theme.id
    Column(modifier.press(onClick = onClick).semantics { selected = on }.background(shown.bg, RoundedCornerShape(10.dp)).border(if (on) 2.dp else 1.dp, if (on) shown.accent else look.hair, RoundedCornerShape(10.dp)).padding(14.dp), Arrangement.spacedBy(14.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) { listOf("previous", "play", "next").forEach { Drawn(Design.shared.slot(it), Design.shared.base(it, null, theme), null, shown.accent, Modifier.size(24.dp)) } }
        Text(theme.name, color = shown.text, style = type(14, 600).copy(fontFamily = design.fontOf(theme.font)))
    }
}
@Composable private fun Yeat(now: DesignLook) {
    val text = look.text; val sheet = look.sheet
    Part("Yeat play button") {
        Cells(96.dp, listOf("wheel", "shutter", "chain", "bell", "circle")) { id, place ->
            Kit(if (id == "circle") "Plain" else Design.shared.buttons.first { it.id == id }.name, now.shape == id, place, { design.change("Play button changed") { it.copy(set = it.set.copy(look = it.set.look.copy(shape = id))) } }) {
                Canvas(Modifier.size(52.dp)) {
                    scale(size.width / 24, size.width / 24, Offset.Zero) {
                        val middle = Offset(12f, 12f); val ring = Design.shared.rings[id]
                        if (ring != null) { drawPath(Drawings.path(ring, true), text); drawCircle(sheet, 6.3f, middle); drawCircle(text, 5.4f, middle) }
                        else if (id == "bell") drawPath(Drawings.path(Design.shared.bell), text) else drawCircle(text, 11f, middle)
                        drawPath(Drawings.path("M10.3 8.9v6.2l5-3.1z"), sheet)
                    }
                }
            }
        }
    }
    Part("Yeat skip buttons") {
        Cells(96.dp, Design.shared.skips) { skip, place ->
            Kit(skip.name, now.skip == skip.id, place, { design.change("Skip buttons changed") { it.copy(set = it.set.copy(look = it.set.look.copy(skip = skip.id))) } }) {
                Row(Modifier.height(52.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                    listOf("previous" to skip.back, "next" to skip.next).forEach { (slot, shape) -> Drawn(Design.shared.slot(slot), if (shape.isEmpty()) DesignBase("style", "default") else DesignBase("shape", shape), null, text, Modifier.size(30.dp)) }
                }
            }
        }
    }
}
@Composable private fun Kit(name: String, on: Boolean, modifier: Modifier, onClick: () -> Unit, art: @Composable () -> Unit) =
    Column(modifier.press(onClick = onClick).semantics { selected = on }.heightIn(min = 104.dp).background(Color.White.copy(alpha = .06f), RoundedCornerShape(10.dp)).then(if (on) Modifier.border(2.dp, look.accent, RoundedCornerShape(10.dp)) else Modifier).padding(6.dp, 12.dp), Arrangement.spacedBy(8.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) { art(); Text(name, style = type(14), textAlign = TextAlign.Center) }

// ---------------------------------------------------------------- pictures

private const val NO_PICTURE = "That file couldn't be opened as a picture. Try a PNG or JPG."
/** Asks for a photo and hands it over made small, as the address the site saves pictures under; null when it is no picture. */
@Composable private fun photoPicker(longest: Int, png: Boolean, done: (String?) -> Unit): () -> Unit {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val then by rememberUpdatedState(done)
    val ask = rememberLauncherForActivityResult(PickVisualMedia()) { picked: Uri? ->
        if (picked != null) scope.launch {
            then(withContext(Dispatchers.IO) {
                try {
                    address(ImageDecoder.decodeBitmap(ImageDecoder.createSource(context.contentResolver, picked)) { decoder, info, _ ->
                        val fit = minOf(1f, longest.toFloat() / max(info.size.width, info.size.height))
                        decoder.setTargetSize((info.size.width * fit).toInt().coerceAtLeast(1), (info.size.height * fit).toInt().coerceAtLeast(1))
                        decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
                    }, png)
                } catch (err: java.io.IOException) { null } catch (err: SecurityException) { null }
            })
        }
    }
    return { ask.launch(PickVisualMediaRequest(PickVisualMedia.ImageOnly)) }
}
private fun address(picture: Bitmap, png: Boolean): String {
    val out = ByteArrayOutputStream()
    picture.compress(if (png) Bitmap.CompressFormat.PNG else Bitmap.CompressFormat.JPEG, 85, out)
    return "data:image/${if (png) "png" else "jpeg"};base64," + Base64.encodeToString(out.toByteArray(), Base64.NO_WRAP)
}

class ColorAsk(val title: String, val value: String, val run: (String) -> Unit)
/** Android has no colour picker of its own: a field for how strong and how light, a bar for the colour, and its number. */
@Composable fun ColorBox(ask: ColorAsk, close: () -> Unit) {
    BackHandler(onBack = close)
    val start = remember { FloatArray(3).also { android.graphics.Color.colorToHSV(android.graphics.Color.parseColor(ask.value), it) } }
    var hue by remember { mutableFloatStateOf(start[0]) }
    var strong by remember { mutableFloatStateOf(start[1]) }
    var light by remember { mutableFloatStateOf(start[2]) }
    var typed by remember { mutableStateOf(ask.value) }
    fun tell() { typed = Color.hsv(hue, strong, light).hex; ask.run(typed) }
    Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = .66f)).pointerInput(Unit) { detectTapGestures { close() } }.imePadding().padding(24.dp), Alignment.Center) {
        Column(Modifier.widthIn(max = 320.dp).background(DARK, RoundedCornerShape(16.dp)).pointerInput(Unit) { detectTapGestures { } }.padding(16.dp), Arrangement.spacedBy(12.dp)) {
            Text(ask.title, color = PALE, style = type(17, 700))
            Canvas(Modifier.fillMaxWidth().height(170.dp).clip(RoundedCornerShape(10.dp)).semantics { contentDescription = "Strength and lightness" }.touches { at, size -> strong = at.x / size.width; light = 1 - at.y / size.height; tell() }) {
                drawRect(Brush.horizontalGradient(listOf(Color.White, Color.hsv(hue, 1f, 1f))))
                drawRect(Brush.verticalGradient(listOf(Color.Transparent, Color.Black)))
                val at = Offset(strong * size.width, (1 - light) * size.height)
                drawCircle(Color.Black, 10.dp.toPx(), at, style = Stroke(1.dp.toPx())); drawCircle(Color.White, 9.dp.toPx(), at, style = Stroke(2.dp.toPx()))
            }
            Canvas(Modifier.fillMaxWidth().height(44.dp).semantics { contentDescription = "Color"; progressBarRangeInfo = ProgressBarRangeInfo(hue, 0f..359f); setProgress { hue = it.coerceIn(0f, 359f); tell(); true } }.touches { at, size -> hue = at.x / size.width * 359; tell() }) {
                val top = 12.dp.toPx(); val round = CornerRadius(6.dp.toPx())
                drawRoundRect(Brush.horizontalGradient((0..6).map { Color.hsv((it * 60 % 360).toFloat(), 1f, 1f) }), Offset(0f, top), Size(size.width, size.height - top * 2), round)
                drawRoundRect(Color.White, Offset((hue / 359 * size.width - 3.dp.toPx()).coerceIn(0f, size.width - 6.dp.toPx()), 6.dp.toPx()), Size(6.dp.toPx(), size.height - 12.dp.toPx()), CornerRadius(3.dp.toPx()))
            }
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                Swatch(Color.hsv(hue, strong, light).hex)
                Field(typed, "Color number", Modifier.weight(1f).testTag("color-number"), height = 44.dp) { text ->
                    typed = text.take(7)
                    if (Regex("#[0-9a-fA-F]{6}").matches(typed)) { val hsv = FloatArray(3); android.graphics.Color.colorToHSV(android.graphics.Color.parseColor(typed), hsv); hue = hsv[0]; strong = hsv[1]; light = hsv[2]; ask.run(typed) }
                }
                Strong("Done", Modifier.testTag("color-done"), close)
            }
        }
    }
}
/** Tells where a finger is from the moment it touches, and keeps the page from moving under it. */
private fun Modifier.touches(tell: (Offset, IntSize) -> Unit) = composed {
    val now by rememberUpdatedState(tell)
    pointerInput(Unit) {
        awaitEachGesture {
            var change = awaitFirstDown().also { it.consume() }
            while (true) {
                now(Offset(change.position.x.coerceIn(0f, size.width.toFloat()), change.position.y.coerceIn(0f, size.height.toFloat())), size)
                change = awaitPointerEvent().changes.firstOrNull { it.id == change.id } ?: break
                if (!change.pressed) break
                change.consume()
            }
        }
    }
}

// ---------------------------------------------------------------- pencils over the real page

private val DARK = Color(0xFF1C2022)
private val PALE = Color(0xFFF3F5F5)
private val NIGHT = Color(0xFF14171A)
@Composable private fun Strong(text: String, modifier: Modifier = Modifier, onClick: () -> Unit) = Box(modifier.press(onClick = onClick).height(44.dp).background(PALE, RoundedCornerShape(9.dp)).padding(horizontal = 20.dp), Alignment.Center) { Text(text, color = NIGHT, style = type(15, 700)) }

@Composable fun Pencils() {
    val nav = LocalNav.current
    val area = design.pencils ?: return
    val density = LocalDensity.current
    fun done() { design.pencils = null; nav.settings = true; nav.customize = "main" }
    BackHandler(onBack = ::done)
    val touch = Modifier.pointerInput(Unit) { detectTapGestures { } }
    val song = model.current
    if (area == "options" && song != null) Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = .35f)), Alignment.BottomCenter) {
        Column(Modifier.fillMaxWidth().background(look.sheet, RoundedCornerShape(topStart = 20.dp, topEnd = 20.dp)).navigationBarsPadding()) { Grabber(); SongMenu(Sheet.SongMenu(song, null)) }
    }
    BoxWithConstraints(Modifier.fillMaxSize().background(Color.Black.copy(alpha = .28f)).then(touch)) {
        val page = with(density) { Rect(0f, 0f, maxWidth.toPx(), maxHeight.toPx()) }
        Design.shared.slots.filter { it.group == area }.forEach { slot ->
            val mark = design.spots.values.filter { it.first == slot.id && it.second.width > 1 && it.second.height > 1 && it.second.overlaps(page) }.maxByOrNull { it.second.width }?.second ?: return@forEach
            with(density) {
                val above = area == "player"
                val wide = if (area == "options") maxWidth - 24.dp else max(mark.width.toDp(), 44.dp)
                val high = max(mark.height.toDp(), 44.dp)
                val lift = if (above) 18.dp else 0.dp
                val x = if (area == "options") 12.dp else mark.center.x.toDp() - wide / 2
                Box(Modifier.offset(x, mark.center.y.toDp() - high / 2 - lift).press("Change ${slot.label}") { design.editing = slot }.testTag("pencil-${slot.id}").semantics { contentDescription = "Change ${slot.label}" }.size(wide, high + lift)) {
                    Canvas(Modifier.fillMaxSize().padding(top = lift)) { drawRoundRect(Color.White.copy(alpha = .5f), cornerRadius = CornerRadius(10.dp.toPx()), style = Stroke(1.dp.toPx(), pathEffect = PathEffect.dashPathEffect(floatArrayOf(4.dp.toPx(), 3.dp.toPx())))) }
                    Box(Modifier.offset(if (area == "options") mark.center.x.toDp() - 7.dp else if (above) wide / 2 - 11.dp else wide / 2 + 5.dp, if (above) 0.dp else (-5).dp).size(22.dp).background(PALE, RoundedCornerShape(6.dp)), Alignment.Center) { Pic(R.drawable.i_edit, 14.dp, NIGHT) }
                }
            }
        }
        Row(Modifier.align(if (area == "player") Alignment.BottomCenter else Alignment.TopCenter).systemBarsPadding().padding(10.dp).widthIn(max = 440.dp).shadow(14.dp, RoundedCornerShape(12.dp)).background(DARK, RoundedCornerShape(12.dp)).padding(start = 16.dp, top = 8.dp, end = 8.dp, bottom = 8.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
            Text("Tap a pencil to change that button", Modifier.weight(1f), PALE, style = type(15))
            Strong("Done", Modifier.testTag("pencils-done"), ::done)
        }
    }
}

// ---------------------------------------------------------------- the button editor

/** A stroke, or a wipe of everything before it when there are no points. */
private class Mark(val points: List<Offset>, val color: Color, val wide: Float, val rub: Boolean)
/** What was drawn on a button. It is kept as a picture; the strokes since then lie on top, so each can be taken back. */
private fun DrawScope.sketch(under: String?, marks: List<Mark>) = scale(size.width / 384, size.height / 384, Offset.Zero) {
    val from = marks.indexOfLast { it.points.isEmpty() }
    if (from < 0) under?.let(Drawings::picture)?.let { drawImage(it, dstSize = IntSize(384, 384)) }
    marks.drop(from + 1).forEach { mark ->
        val path = Path().apply { moveTo(mark.points[0].x, mark.points[0].y); if (mark.points.size == 1) lineTo(mark.points[0].x + .01f, mark.points[0].y); mark.points.drop(1).forEach { lineTo(it.x, it.y) } }
        drawPath(path, if (mark.rub) Color.Black else mark.color, style = Stroke(mark.wide, cap = StrokeCap.Round, join = StrokeJoin.Round), blendMode = if (mark.rub) BlendMode.Clear else BlendMode.SrcOver)
    }
}

@Composable fun ButtonEditor(first: Slot) {
    var slot by remember { mutableStateOf(first) }
    val drafts = remember { mutableStateMapOf(first.id to (design.conf(first.id) ?: DesignSlot())) }
    var marks by remember { mutableStateOf(emptyList<Mark>()) }
    var tab by remember { mutableStateOf("icons") }
    var rub by remember { mutableStateOf(false) }
    var pen by remember { mutableStateOf("#ff4438") }
    var wide by remember { mutableFloatStateOf(22f) }
    var problem by remember { mutableStateOf("") }
    var asked by remember { mutableStateOf(false) }
    val draft = drafts[slot.id] ?: DesignSlot()
    val base = Design.shared.base(slot.id, draft, design.look)
    fun set(change: (DesignSlot) -> DesignSlot) { asked = false; problem = ""; drafts[slot.id] = change(drafts[slot.id] ?: DesignSlot()) }
    val photo = photoPicker(256, true) { src -> if (src == null) problem = NO_PICTURE else set { it.copy(base = DesignBase("img", src)) } }

    /** Turns the strokes into the picture that is saved with the button. */
    fun keepInk() {
        if (marks.isEmpty()) return
        val page = ImageBitmap(384, 384)
        CanvasDrawScope().draw(Density(1f), LayoutDirection.Ltr, Canvas(page), Size(384f, 384f)) { sketch(drafts[slot.id]?.ink, marks) }
        val pixels = IntArray(384 * 384).also { page.readPixels(it) }
        val ink = if (pixels.all { it ushr 24 == 0 }) null else address(page.asAndroidBitmap(), true)
        drafts[slot.id] = (drafts[slot.id] ?: DesignSlot()).copy(ink = ink)
        marks = emptyList()
    }
    fun save() {
        keepInk()
        val edits = drafts.toMap()
        design.edit { state -> state.copy(set = state.set.copy(slots = (state.set.slots + edits).filterValues { !it.isEmpty })) }
        design.editing = null
    }
    fun close() {
        val dirty = marks.isNotEmpty() || drafts.any { it.value != (design.conf(it.key) ?: DesignSlot()) }
        if (dirty && !asked) { asked = true; problem = "Not saved yet. Tap Save to keep it, or close again to throw it away." } else design.editing = null
    }
    BackHandler(onBack = ::close)

    @Composable fun Label(text: String, pad: Dp = 16.dp, onClick: () -> Unit) = Box(Modifier.press(onClick = onClick).height(44.dp).background(Color(0xFF34393C), RoundedCornerShape(10.dp)).padding(horizontal = pad), Alignment.Center) { Text(text, style = type(14, 600), maxLines = 1) }
    @Composable fun Segments(list: List<Pair<String, String>>, now: String, modifier: Modifier = Modifier.padding(vertical = 10.dp), pick: (String) -> Unit) = Row(modifier.background(Color(0xFF121517), RoundedCornerShape(10.dp)).padding(3.dp), Arrangement.spacedBy(3.dp)) {
        list.forEach { (id, name) -> Box(Modifier.weight(1f).press(role = Role.Tab) { pick(id) }.testTag("tab-$id").semantics { selected = id == now }.height(40.dp).background(if (id == now) Color(0xFF3A4043) else Color.Transparent, RoundedCornerShape(8.dp)), Alignment.Center) { Text(name, color = if (id == now) Color.White else Color(0xFFB9C0C2), style = type(14, 600), maxLines = 1) } }
    }
    @Composable fun Line(name: String, onClick: (() -> Unit)? = null, end: @Composable () -> Unit) = Row(Modifier.fillMaxWidth().then(if (onClick != null) Modifier.press(onClick = onClick) else Modifier).heightIn(min = 46.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) { Text(name, Modifier.weight(1f), style = type(15)); end() }
    @Composable fun Fill() = Row(Modifier.fillMaxWidth().toggleable(draft.fill, remember { MutableInteractionSource() }, null, role = Role.Checkbox) { on -> set { it.copy(fill = on) } }.heightIn(min = 46.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) { Text("Fill the whole button", Modifier.weight(1f), style = type(15)); Checkbox(draft.fill, 22.dp) }

    CompositionLocalProvider(LocalContentColor provides PALE) {
        Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = .6f)).pointerInput(Unit) { detectTapGestures { close() } }.systemBarsPadding().padding(8.dp), Alignment.Center) {
            Column(Modifier.widthIn(max = 440.dp).background(DARK, RoundedCornerShape(16.dp)).pointerInput(Unit) { detectTapGestures { } }.verticalScroll(rememberScrollState()).padding(16.dp, 14.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text(slot.label, Modifier.weight(1f).semantics { heading() }, style = type(20, 700))
                    Box(Modifier.press { close() }.size(44.dp), Alignment.Center) { Pic(R.drawable.i_close, 20.dp, PALE, "Close without saving", slot = null) }
                }
                if (first.pair.isNotEmpty()) Segments(listOf(first.id, first.pair).map(Design.shared::slot).sortedByDescending { it.id }.map { it.id to it.label }, slot.id) { id -> keepInk(); slot = Design.shared.slot(id); if (id !in drafts) drafts[id] = design.conf(id) ?: DesignSlot() }

                val solid = (slot.id == "play" || slot.id == "pause") && design.look.shape != "none"
                val tone = when (slot.tone) { "green" -> look.accent; "bg" -> if (solid) look.bg else look.text; "accent-ink" -> look.ink; "dim" -> look.dim; else -> look.text }
                val color = (draft.color ?: if (draft.fill) null else draft.bg?.let(::inkOn))?.let(::paint) ?: tone
                Box(Modifier.size(240.dp).clip(RoundedCornerShape(14.dp)).background(draft.bg?.let(::paint) ?: if (solid) look.text else look.bg).border(1.dp, Color(0xFF3A4043), RoundedCornerShape(14.dp)).testTag("stage").semantics { contentDescription = "Drawing area" }.then(if (tab != "draw") Modifier else Modifier.pointerInput(slot) {
                    awaitEachGesture {
                        val down = awaitFirstDown(); down.consume()
                        asked = false; problem = ""
                        fun at(place: Offset) = place * (384f / size.width)
                        marks = marks + Mark(listOf(at(down.position)), paint(pen), wide, rub)
                        while (true) {
                            val move = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                            if (!move.pressed) break
                            move.consume()
                            marks = marks.dropLast(1) + marks.last().let { Mark(it.points + at(move.position), it.color, it.wide, it.rub) }
                        }
                    }
                })) {
                    Drawn(slot, base, null, color, Modifier.fillMaxSize())
                    Canvas(Modifier.fillMaxSize().graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }) { sketch(draft.ink, marks) }
                }
                Segments(listOf("icons" to "Icons", "upload" to "Upload", "draw" to "Draw", "look" to "Style"), tab) { tab = it }

                Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                    when (tab) {
                        "upload" -> {
                            Label(if (base.t == "img") "Choose another picture" else "Choose a picture") { photo() }
                            if (base.t == "img") Fill()
                            Text("PNGs with a see-through background look best. You can draw on top of it after.", color = Color(0xFFB9C0C2), style = type(14))
                        }
                        "draw" -> {
                            Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                                Segments(listOf("pencil" to "Pencil", "eraser" to "Eraser"), if (rub) "eraser" else "pencil", Modifier.weight(1f)) { rub = it == "eraser" }
                                Label("Undo", 12.dp) { marks = marks.dropLast(1) }
                                Label("Clear", 12.dp) { marks = marks + Mark(emptyList(), Color.Black, 0f, false) }
                            }
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                listOf("#ffffff", "#111111", "#ff4438", "#ff9a4a", "#ffd84a", "#4ce364", "#5cc8ff").forEach { one ->
                                    Box(Modifier.weight(1f).press("Pencil color $one") { pen = one; rub = false }.height(44.dp), Alignment.Center) { Box(Modifier.size(34.dp).then(if (pen == one) Modifier.border(2.dp, Color.White, CircleShape) else Modifier).padding(4.dp).background(paint(one), CircleShape).border(1.dp, Color(0xFF6A7274), CircleShape)) }
                                }
                                Box(Modifier.press("Any pencil color") { design.picking = ColorAsk("Pencil color", pen) { pen = it; rub = false } }.height(44.dp), Alignment.Center) { Swatch(pen) }
                            }
                            Line("Pencil size") { Slider("Pencil size", wide, 4f..80f, PALE, Modifier.width(190.dp)) { wide = it } }
                            if (slot.button) Fill()
                            Label(if (base.t == "blank") "Bring the icon back" else "Hide the icon and draw from scratch") { set { it.copy(base = if (base.t == "blank") null else DesignBase("blank")) } }
                        }
                        "look" -> {
                            val icon = draft.color ?: "#ffffff"; val ground = draft.bg ?: "#222222"
                            Line("Icon color", { design.picking = ColorAsk("Icon color", icon) { new -> set { it.copy(color = new) } } }) { Swatch(icon) }
                            if (slot.button) Line("Button color", { design.picking = ColorAsk("Button color", ground) { new -> set { it.copy(bg = new) } } }) { Swatch(ground) }
                            Line("Size") { Slider("Size", (draft.size * 100).toFloat(), 50f..180f, PALE, Modifier.width(190.dp)) { new -> set { it.copy(size = new.roundToInt() / 100.0) } } }
                            Label("Use the theme's color and size") { set { it.copy(color = null, bg = null, size = 1.0) } }
                        }
                        // the drawing area stays on screen while this list is looked through
                        else -> LazyVerticalGrid(GridCells.Adaptive(48.dp), Modifier.height(210.dp), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                            items(Design.shared.styles.map { DesignBase("style", it.id) to it.name } + Design.shared.shapes.map { DesignBase("shape", it.id) to it.name }) { (value, name) ->
                                val on = base == value
                                // choosing what the theme already uses means "follow the theme" again
                                Box(Modifier.press { set { it.copy(base = value.takeIf { it != Design.shared.base(slot.id, null, design.look) }) } }.testTag("base-${value.v}").semantics { contentDescription = name; selected = on }.fillMaxWidth().height(48.dp).background(Color(0xFF272C2F), RoundedCornerShape(10.dp)).then(if (on) Modifier.border(2.dp, Color.White, RoundedCornerShape(10.dp)) else Modifier), Alignment.Center) { Drawn(slot, value, null, PALE, Modifier.size(24.dp)) }
                            }
                        }
                    }
                }
                if (problem.isNotEmpty()) Text(problem, Modifier.fillMaxWidth().padding(top = 6.dp), Color(0xFFFFA79F), style = type(14))
                Row(Modifier.fillMaxWidth().padding(top = 12.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
                    Box(Modifier.press { marks = emptyList(); set { DesignSlot() } }.height(44.dp).padding(horizontal = 14.dp), Alignment.Center) { Text("Reset button", style = type(15, 600)) }
                    Strong("Save", Modifier.testTag("editor-save").width(180.dp), ::save)
                }
            }
        }
    }
}
