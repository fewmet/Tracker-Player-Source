package app.trackerplayer

import androidx.annotation.DrawableRes
import androidx.compose.animation.core.*
import androidx.compose.foundation.*
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.interaction.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.*
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.*
import androidx.compose.ui.focus.*
import androidx.compose.ui.graphics.*
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.*
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.*
import androidx.compose.ui.text.style.*
import androidx.compose.ui.unit.*
import coil3.compose.AsyncImage
import coil3.request.ImageRequest

// The site's own shapes and sizes (site-look/look.txt), so that the app and the page look the same.

/** Text by the site's numbers: size, weight and the space between letters in CSS pixels. */
fun type(size: Number, weight: Int = 400, spacing: Number = 0, line: Number = size.toFloat() * 1.32f) =
    TextStyle(fontSize = size.toFloat().sp, lineHeight = line.toFloat().sp, fontWeight = FontWeight(weight), letterSpacing = spacing.toFloat().sp, fontFamily = design.font)

/** One of the site's own drawings, or what the listener or the theme put in its place. [slot] is the button as Customize knows it. */
@Composable fun Pic(@DrawableRes icon: Int, size: Dp, tint: Color = look.text, label: String? = null, slot: String? = slotOf(icon), off: Boolean = false) {
    if (slot == null) Icon(painterResource(icon), label, Modifier.size(size), tint)
    else SlotIcon(slot, size, tint, label, off) { place, color -> Icon(painterResource(icon), label, place, color) }
}

/** Everything that can be tapped gives in a little, as on the site. Android makes the place to hit 48 dp by itself. */
fun Modifier.press(label: String? = null, enabled: Boolean = true, role: Role? = Role.Button, onClick: () -> Unit) = composed {
    val touches = remember { MutableInteractionSource() }
    val down by touches.collectIsPressedAsState()
    val size by animateFloatAsState(if (down) .96f else 1f, tween(120), label = "press")
    graphicsLayer { scaleX = size; scaleY = size; alpha = if (down) .75f else 1f }.clickable(touches, null, enabled, label, role, onClick)
}

@Composable fun RoundBtn(@DrawableRes icon: Int, label: String, modifier: Modifier = Modifier, size: Dp = 34.dp, drawing: Dp = 17.dp, tint: Color = look.text, ground: Color = Color.Transparent, enabled: Boolean = true, onClick: () -> Unit) =
    Box(modifier.press(enabled = enabled, onClick = onClick).size(size).grounded(slotOf(icon).takeIf { it == "more" || it == "settings" || it == "close" }, ground, CircleShape), Alignment.Center) { Pic(icon, drawing, tint, label) }

/** "Play all" and "Shuffle all". */
@Composable fun Pill(text: String, @DrawableRes icon: Int?, modifier: Modifier = Modifier, strong: Boolean = false, enabled: Boolean = true, onClick: () -> Unit) {
    val pack = design.look.pack != null
    val metal = if (pack && strong) Drawings.metal else null
    val ground = if (metal == null) Modifier.background(if (strong) look.accent else look.soft, CircleShape) else Modifier.clip(CircleShape).paint(androidx.compose.ui.graphics.painter.BitmapPainter(metal), sizeToIntrinsics = false, contentScale = ContentScale.Crop)
    Row(modifier.press(enabled = enabled, onClick = onClick).alpha(if (enabled) 1f else .45f).height(38.dp).then(ground).padding(horizontal = 16.dp), Arrangement.spacedBy(7.dp), Alignment.CenterVertically) {
        val ink = if (strong) look.ink else look.accent
        if (icon != null) Pic(icon, if (pack) 26.dp else 15.dp, ink, slot = when (icon) { R.drawable.i_play -> "playAll"; R.drawable.i_shuffle -> "shuffleAll"; else -> slotOf(icon) })
        Text(text, color = ink, style = type(14, 600, -.2), maxLines = 1)
    }
}

/** A choice in a row of choices: the sections of a tracker, the filters of the search. */
@Composable fun Chip(text: String, on: Boolean, onClick: () -> Unit) =
    Box(Modifier.press(role = Role.Tab, onClick = onClick).semantics { selected = on }.height(33.dp).background(if (on) look.accent else look.surface, CircleShape).border(1.dp, if (on) look.accent else look.hair, CircleShape).padding(horizontal = 13.dp), Alignment.Center) {
        Text(text, color = if (on) look.ink else look.muted, style = type(12.5, 600), maxLines = 1)
    }

@Composable fun SmallPill(text: String, modifier: Modifier = Modifier, on: Boolean = false, onClick: () -> Unit) =
    Box(modifier.press(onClick = onClick).height(32.dp).background(if (on) look.soft else look.surfaceHigh, CircleShape).padding(horizontal = 14.dp), Alignment.Center) { Text(text, color = if (on) look.bright else look.text, style = type(13, 600, -.1), maxLines = 1) }

@Composable fun LinkBtn(text: String, modifier: Modifier = Modifier, tint: Color = look.accent, onClick: () -> Unit) = Text(text, modifier.press(onClick = onClick).padding(vertical = 6.dp), tint, style = type(13, 600))

/** The line over a list of things to tick. */
@Composable fun PickBar(picked: Int, of: Int, modifier: Modifier = Modifier, all: () -> Unit, clear: () -> Unit, cancel: (() -> Unit)? = null) = Row(modifier, Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
    LinkBtn("Select all", onClick = all)
    LinkBtn("Clear", onClick = clear)
    if (cancel != null) LinkBtn("Cancel", onClick = cancel)
    Text(if (picked == 0) "none selected" else "$picked of $of selected", Modifier.weight(1f), look.dim, style = type(12.5), textAlign = androidx.compose.ui.text.style.TextAlign.End)
}
/** The wide button under such a list. */
@Composable fun GoBtn(text: String, enabled: Boolean, modifier: Modifier = Modifier, onClick: () -> Unit) =
    Box(modifier.fillMaxWidth().press(enabled = enabled, onClick = onClick).height(46.dp).background(if (enabled) look.accent else look.surfaceHigh, CircleShape), Alignment.Center) { Text(text, color = if (enabled) look.ink else look.dim, style = type(15, 700)) }

@Composable fun Capitals(text: String, modifier: Modifier = Modifier) = Text(text.uppercase(), modifier.semantics { contentDescription = text }, look.dim, style = type(12, 700, .7))

/** The top of every sheet: a way back, the title, the round cross, and a line in small capitals. */
@Composable fun SheetTop(title: String, sub: String = "", back: Pair<String, () -> Unit>? = null, side: Dp = 21.dp, close: () -> Unit, end: @Composable () -> Unit = {}) =
    Column(Modifier.padding(horizontal = side).padding(bottom = 12.dp)) {
        if (back != null) Row(Modifier.press("Back to ${back.first}", onClick = back.second).height(30.dp), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) { Pic(R.drawable.i_back, 15.dp, look.accent, "Back"); Text(back.first, color = look.accent, style = type(15, 600)) }
        Row(Modifier.heightIn(min = 32.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
            Text(title, Modifier.weight(1f).semantics { heading() }, style = type(22, 700, -.5), maxLines = 2, overflow = TextOverflow.Ellipsis)
            end()
            RoundBtn(R.drawable.i_close, "Close", size = 32.dp, drawing = 15.dp, tint = look.muted, ground = look.surfaceHigh, onClick = close)
        }
        if (sub.isNotEmpty()) Capitals(sub, Modifier.padding(top = 5.dp))
    }

@Composable fun Checkbox(on: Boolean, size: Dp) = Box(Modifier.size(size).then(if (on) Modifier.background(look.accent, RoundedCornerShape(6.dp)) else Modifier.border(2.dp, Color.White.copy(alpha = .26f), RoundedCornerShape(6.dp))), Alignment.Center) { if (on) Pic(R.drawable.i_check, size * .72f, look.ink) }

/** The site's thin line under a row. */
fun Modifier.line(strength: Float = .07f) = drawBehind { drawRect(Color.White.copy(alpha = strength), androidx.compose.ui.geometry.Offset(0f, size.height - 1.dp.toPx()), androidx.compose.ui.geometry.Size(size.width, 1.dp.toPx())) }

@Composable fun Grabber(modifier: Modifier = Modifier) = Box(modifier.fillMaxWidth().padding(top = 11.dp, bottom = 13.dp), Alignment.Center) { Box(Modifier.size(36.dp, 5.dp).background(Color.White.copy(alpha = .22f), CircleShape)) }

/** The site's text field; with an icon it is the one for searching. */
@Composable fun Field(value: String, hint: String, modifier: Modifier = Modifier, secret: Boolean = false, last: Boolean = true, @DrawableRes icon: Int? = null, height: Dp = 46.dp, boxed: Boolean = false, tall: Boolean = false, onDone: () -> Unit = {}, onChange: (String) -> Unit) {
    val touches = remember { MutableInteractionSource() }
    val typing by touches.collectIsFocusedAsState()
    BasicTextField(value, onChange, modifier.fillMaxWidth().semantics { contentDescription = hint }, textStyle = type(16).copy(color = look.text), singleLine = !tall, minLines = if (tall) 5 else 1, maxLines = if (tall) 10 else 1, interactionSource = touches, cursorBrush = SolidColor(look.accent),
        visualTransformation = if (secret) PasswordVisualTransformation() else VisualTransformation.None,
        keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, keyboardType = if (secret) KeyboardType.Password else KeyboardType.Text, imeAction = if (tall) ImeAction.Default else if (icon != null) ImeAction.Search else if (last) ImeAction.Done else ImeAction.Next),
        keyboardActions = KeyboardActions(onDone = { onDone() }, onSearch = { onDone() })) { inner ->
        Row((if (tall) Modifier else Modifier.height(height)).background(Color.White.copy(alpha = if (boxed) .06f else .1f), RoundedCornerShape(12.dp)).then(if (boxed) Modifier.border(1.dp, if (typing) look.accent else Color.White.copy(alpha = .14f), RoundedCornerShape(12.dp)) else if (typing) Modifier.border(2.dp, look.soft, RoundedCornerShape(12.dp)) else Modifier).padding(start = 13.dp, end = if (icon != null) 6.dp else 13.dp).padding(vertical = if (tall) 12.dp else 0.dp), Arrangement.spacedBy(9.dp), Alignment.CenterVertically) {
            if (icon != null) Pic(icon, 16.dp, look.dim, slot = "searchField")
            Box(Modifier.weight(1f)) { if (value.isEmpty()) Text(hint, color = look.dim, style = type(16), maxLines = 1, overflow = TextOverflow.Ellipsis); inner() }
            if (icon != null && value.isNotEmpty()) RoundBtn(R.drawable.i_clear, "Clear search", size = 30.dp, drawing = 18.dp, tint = look.dim) { onChange("") }
        }
    }
}

/** The cover of the song that is on, blurred and strong in colour, behind the player. */
@Composable fun Ambient(url: String) = Box(Modifier.fillMaxSize().background(look.bg).clipToBounds()) {
    val context = LocalContext.current
    val vivid = remember { ColorFilter.colorMatrix(ColorMatrix().apply { setToSaturation(2f) }) }
    androidx.compose.animation.Crossfade(url, animationSpec = tween(700), label = "ambient") { now ->
        // loaded very small first: what is left after such a blur is the same, and older phones, which cannot blur, show it soft too
        if (now.isNotEmpty()) AsyncImage(remember(now) { ImageRequest.Builder(context).data(Site.address(now)).size(24).build() }, null, Modifier.fillMaxSize().graphicsLayer { scaleX = 1.7f; scaleY = 1.7f }.blur(60.dp, BlurredEdgeTreatment.Unbounded).alpha(.55f), contentScale = ContentScale.Crop, colorFilter = vivid, filterQuality = FilterQuality.High)
    }
    val bg = look.bg
    val glow = look.accent.copy(alpha = .1f)
    Canvas(Modifier.fillMaxSize()) {
        drawRect(Brush.radialGradient(listOf(glow, Color.Transparent), androidx.compose.ui.geometry.Offset(size.width / 2, 0f), size.height * .36f))
        drawRect(Brush.verticalGradient(0f to bg.copy(alpha = .45f), .45f to bg.copy(alpha = .8f), .78f to bg.copy(alpha = .96f), 1f to bg))
    }
    design.state.set.bg?.let { own -> remember(own.src) { Drawings.picture(own.src) }?.let { picture ->
        Image(picture, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
        Box(Modifier.fillMaxSize().background(bg.copy(alpha = own.dim.toFloat())))
    } }
}

/** A page over the player. It leaves the tab bar free, and a pull on its top puts it away. */
@Composable fun Slide(open: Boolean, room: Dp, close: () -> Unit, content: @Composable () -> Unit) {
    val context = LocalContext.current
    val still = remember { android.provider.Settings.Global.getFloat(context.contentResolver, android.provider.Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f }
    val away by animateFloatAsState(if (open) 0f else 1f, if (still) snap() else tween(340, easing = CubicBezierEasing(.22f, 1f, .36f, 1f)), label = "slide")
    if (!open && away == 1f) return
    var pulled by remember { mutableFloatStateOf(0f) }
    val settled by animateFloatAsState(pulled, if (pulled > 0) snap() else tween(200), label = "pull")
    val far = with(LocalDensity.current) { 110.dp.toPx() }
    val shape = RoundedCornerShape(topStart = 20.dp, topEnd = 20.dp)
    Box(Modifier.fillMaxSize().drawBehind { drawRect(Color.Black, alpha = .35f * (1 - away)) }) {
        Column(Modifier.fillMaxSize().statusBarsPadding().padding(top = 10.dp).graphicsLayer { translationY = away * (size.height + 80.dp.toPx()) + settled }.clip(shape).background(look.sheet).border(1.dp, Brush.verticalGradient(0f to look.hair, .06f to Color.Transparent), shape)
            .pointerInput(Unit) { detectVerticalDragGestures(onDragEnd = { if (pulled > far) close(); pulled = 0f }, onDragCancel = { pulled = 0f }) { _, by -> pulled = (pulled + by).coerceAtLeast(0f) } }
            .clickable(remember { MutableInteractionSource() }, null, onClick = {}).padding(bottom = room)) {
            Grabber(Modifier.clickable(remember { MutableInteractionSource() }, null, onClickLabel = "Close", onClick = close))
            Box(Modifier.fillMaxSize()) { content() }
        }
    }
}

/** The site's small window in the middle: a name to type, a question, or a notice. */
class Ask(val title: String, val text: String = "", val button: String, @param:DrawableRes val icon: Int? = null,
    /** What the field starts with; null when there is nothing to type. */
    val value: String? = null, val hint: String = "Playlist name",
    /** "Don't show this again": what [run] gets is "yes" when it was ticked. */
    val tick: Boolean = false, val danger: Boolean = false, val cancel: Boolean = true, val pink: Boolean = false, val no: String = "Cancel", val run: (String) -> Unit)
val Pink = Color(0xFFFF5C7A)

@Composable fun AskBox(ask: Ask, close: () -> Unit) {
    var text by remember(ask) { mutableStateOf(TextFieldValue(ask.value ?: "", androidx.compose.ui.text.TextRange(ask.value?.length ?: 0))) }
    var ticked by remember(ask) { mutableStateOf(false) }
    val focus = remember { FocusRequester() }
    val ready = ask.value == null || text.text.isNotBlank()
    fun finish() { if (ready) { close(); ask.run(if (ask.tick) (if (ticked) "yes" else "") else text.text.trim()) } }
    Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = .66f)).clickable(remember { MutableInteractionSource() }, null) { if (ask.cancel) close() }.imePadding().padding(24.dp), Alignment.Center) {
        Column(Modifier.widthIn(max = 320.dp).shadow(30.dp, RoundedCornerShape(20.dp)).background(look.dialog, RoundedCornerShape(20.dp)).border(1.dp, look.surfaceHigh, RoundedCornerShape(20.dp)).clickable(remember { MutableInteractionSource() }, null, onClick = {}).padding(20.dp, 22.dp, 20.dp, 18.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            if (ask.icon != null) { Box(Modifier.size(44.dp).background(if (ask.pink) Pink.copy(alpha = .16f) else look.soft, CircleShape), Alignment.Center) { Pic(ask.icon, 24.dp, if (ask.pink) Pink else look.accent) }; Spacer(Modifier.height(13.dp)) }
            Text(ask.title, Modifier.semantics { heading() }, style = type(17, 700, -.3), textAlign = TextAlign.Center)
            if (ask.text.isNotEmpty()) Text(ask.text, Modifier.padding(top = 8.dp), look.muted, style = type(13.5, line = 19.5), textAlign = TextAlign.Center)
            if (ask.value != null) {
                BasicTextField(text, { if (it.text.length <= 60) text = it }, Modifier.padding(top = 14.dp).fillMaxWidth().focusRequester(focus).testTag("name").semantics { contentDescription = ask.hint }, textStyle = type(16).copy(color = look.text), singleLine = true, cursorBrush = SolidColor(look.accent),
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done), keyboardActions = KeyboardActions(onDone = { finish() })) { inner ->
                    Box(Modifier.height(44.dp).background(look.hair, RoundedCornerShape(12.dp)).border(2.dp, look.soft, RoundedCornerShape(12.dp)).padding(horizontal = 13.dp), Alignment.CenterStart) { if (text.text.isEmpty()) Text(ask.hint, color = look.dim, style = type(16)); inner() }
                }
                LaunchedEffect(ask) { focus.requestFocus() }
            }
            if (ask.tick) Row(Modifier.padding(top = 18.dp).fillMaxWidth().press(role = Role.Checkbox) { ticked = !ticked }.semantics { toggleableState = androidx.compose.ui.state.ToggleableState(ticked) }.height(44.dp).background(Color.White.copy(alpha = .06f), RoundedCornerShape(12.dp)).padding(horizontal = 12.dp), Arrangement.spacedBy(11.dp), Alignment.CenterVertically) {
                Checkbox(ticked, 22.dp); Text("Don't show this again", style = type(14, 500))
            }
            Row(Modifier.padding(top = if (ask.tick) 14.dp else 18.dp), Arrangement.spacedBy(10.dp)) {
                if (ask.cancel) MainButton(ask.no, Modifier.weight(1f), quiet = true, onClick = close)
                MainButton(ask.button, Modifier.weight(1f).testTag("ask-ok"), enabled = ready, ground = if (ask.pink) Pink else if (ask.danger) Color(0xFFE6474D) else look.accent, ink = if (ask.pink) Color(0xFF2A0510) else if (ask.danger) Color.White else look.ink) { finish() }
            }
        }
    }
}
