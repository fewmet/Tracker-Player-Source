package app.trackerplayer

import kotlinx.coroutines.flow.first
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.LinearOutSlowInEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.animation.core.tween
import androidx.compose.ui.draw.shadow
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.interaction.collectIsDraggedAsState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.*
import androidx.compose.ui.zIndex
import app.trackerplayer.core.*
import kotlinx.coroutines.delay
import kotlin.math.abs
import kotlin.math.min
import kotlin.math.sin
import kotlin.random.Random

/** The site's bar: thin, with a round knob, the time gone on the left and the time left on the right. */
@Composable private fun SeekBar(modifier: Modifier = Modifier) {
    var held by remember { mutableStateOf<Float?>(null) }
    val now by produceState(model.position, model.current, model.playing) { while (true) { value = model.position; delay(250) } }
    val end = model.seconds.toFloat().coerceAtLeast(1f)
    val at = held ?: now.toFloat().coerceIn(0f, end)
    val length by rememberUpdatedState(end)
    val accent = look.accent
    fun letGo() { held?.let { model.seek(it.toDouble()) }; held = null }
    val own = design.conf("knob") != null || design.base("knob") != DesignBase("style", "default")
    Column(modifier) {
        BoxWithConstraints(contentAlignment = Alignment.CenterStart) {
        Canvas(Modifier.fillMaxWidth().height(26.dp).testTag("seek").semantics {
            contentDescription = "Position in the song"; stateDescription = clock(at.toDouble())
            progressBarRangeInfo = ProgressBarRangeInfo(at, 0f..end); setProgress { model.seek(it.toDouble()); true }
        }.pointerInput(Unit) {
            awaitEachGesture {
                val down = awaitFirstDown(); down.consume()
                try {
                held = (down.position.x / size.width).coerceIn(0f, 1f) * length
                while (true) {
                    val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                    if (!change.pressed) break
                    held = (change.position.x / size.width).coerceIn(0f, 1f) * length; change.consume()
                }
                letGo()
                } finally { held = null } // also when the touch is taken away: the bar would stay where it was held
            }
        }) {
            val y = size.height / 2; val x = size.width * at / end; val half = 3.dp.toPx()
            drawLine(Color.White.copy(alpha = .16f), Offset(half, y), Offset(size.width - half, y), half * 2, StrokeCap.Round)
            if (x > half * 2) drawLine(accent, Offset(half, y), Offset(x - half, y), half * 2, StrokeCap.Round)
            if (!own) drawCircle(Color.White, (if (held == null) 6 else 9).dp.toPx(), Offset(x, y))
        }
        Box(Modifier.offset(maxWidth * (at / end) - 12.dp)) { SlotIcon("knob", 24.dp, look.text, null) { place, _ -> Box(place) } }
        }
        val style = type(11.5, 600, .2).copy(fontFeatureSettings = "tnum")
        Row { Text(clock(at.toDouble()), Modifier.weight(1f).testTag("position"), look.dim, style = style); Text(if (model.seconds > 0) "-" + clock((model.seconds - at).coerceAtLeast(0.0)) else "0:00", color = look.dim, style = style) }
    }
}

@Composable fun PlayerScreen() {
    val nav = LocalNav.current
    val song = model.current
    val artist = model.artist
    Column(Modifier.fillMaxSize().statusBarsPadding().padding(horizontal = 24.dp).then(if (nav.covered) Modifier.clearAndSetSemantics { } else Modifier), horizontalAlignment = Alignment.CenterHorizontally) {
        Row(Modifier.padding(top = 16.dp).fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
            Row(Modifier.press("Choose a tracker") { nav.sheet = Sheet.Artists }.testTag("artist").spot("switch").height(34.dp).background(look.surface, CircleShape).border(1.dp, look.hair, CircleShape).padding(start = 9.dp, end = 12.dp), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
                Cover(artist?.name ?: "", model.photos[artist?.key] ?: "", Modifier.size(18.dp), corner = 9.dp)
                Text(artist?.name ?: "Tracker Player", Modifier.widthIn(max = 150.dp), style = type(14, 700, -.2), maxLines = 1, overflow = TextOverflow.Ellipsis)
                Pic(R.drawable.i_pick, 11.dp, look.muted)
            }
            Text(model.playingFrom.uppercase(), Modifier.weight(1f), look.muted, style = type(11, 700, .8), maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = androidx.compose.ui.text.style.TextAlign.Center)
            RoundBtn(R.drawable.i_settings, "Settings", ground = look.surface) { nav.settings = true }
        }
        BoxWithConstraints(Modifier.weight(1f).fillMaxWidth().padding(vertical = 14.dp), Alignment.Center) {
            val scale by animateFloatAsState(if (song != null && model.playing) 1f else .88f, tween(400), label = "cover")
            val side = min(maxWidth, maxHeight)
            val corner = if (design.look.corners == 12.0) 12.dp else side * (design.look.corners / 100).toFloat()
            val place = Modifier.size(side).graphicsLayer { scaleX = scale; scaleY = scale }.shadow(28.dp, RoundedCornerShape(corner))
            if (song != null) Cover(song.era, model.coverFor(song.era, song), place, model.movingFor(song.era, song.artist), corner, playVideo = !nav.covered, large = true)
            else Box(place.background(Color(0xFF14181A), RoundedCornerShape(corner)), Alignment.Center) { Text("No Cover Art", color = look.dim, style = type(13, 600)) }
        }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            Column(Modifier.weight(1f), Arrangement.spacedBy(3.dp)) {
                Text(song?.let { songHeading(it, model.titles) } ?: "Nothing playing", Modifier.testTag("title"), style = type(21, 700, -.5, 26), maxLines = 2, overflow = TextOverflow.Ellipsis)
                if (song != null) Text(song.era, Modifier.press("Open this era") { model.goToEra(song, nav) }, look.accent, style = type(17, 500, -.3), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            RoundBtn(R.drawable.i_more, "More options", ground = look.surfaceHigh, enabled = song != null) { if (song != null) nav.sheet = Sheet.SongMenu(song, null) }
        }
        Box(Modifier.padding(top = 11.dp).fillMaxWidth().height(18.dp)) { if (song != null) SongFacts(song, false) }
        SeekBar(Modifier.padding(top = 8.dp))
        Row(Modifier.padding(top = 6.dp), Arrangement.spacedBy(34.dp), Alignment.CenterVertically) {
            Box(Modifier.press { model.previous() }.size(56.dp).grounded("previous", Color.Transparent, CircleShape), Alignment.Center) { Pic(R.drawable.i_back_song, 32.dp, label = "Previous song") }
            Box(Modifier.press { model.playPause() }.testTag("play")) { PlayFace(72.dp, 32.dp) }
            Box(Modifier.press { model.next() }.size(56.dp).grounded("next", Color.Transparent, CircleShape), Alignment.Center) { Pic(R.drawable.i_next_song, 32.dp, label = "Next song") }
        }
        Row(Modifier.fillMaxWidth().padding(top = 16.dp, bottom = 18.dp), Arrangement.SpaceBetween) {
            Extra(R.drawable.i_lyrics, "Lyrics", false, Modifier.testTag("lyrics").offset((-8).dp)) { nav.lyrics = true }
            Extra(R.drawable.i_shuffle, if (model.shuffle) "Shuffle is on" else "Shuffle is off", model.shuffle) { model.toggleShuffle() }
            Extra(R.drawable.i_loop, if (model.looping) "Loop is on" else "Loop is off", model.looping, Modifier.testTag("loop")) { model.toggleLoop() }
            Extra(R.drawable.i_queue, "Up next", false, Modifier.offset(8.dp)) { nav.queue = true }
        }
    }
}
/** [on] puts the site's small dot under an icon that is switched on. */
@Composable private fun Extra(icon: Int, label: String, on: Boolean, modifier: Modifier = Modifier, onClick: () -> Unit) = Box(modifier.press(onClick = onClick).size(44.dp).grounded(slotOf(icon), Color.Transparent, CircleShape), Alignment.Center) {
    Pic(icon, 22.dp, if (on) look.accent else look.muted, label, off = (icon == R.drawable.i_shuffle || icon == R.drawable.i_loop) && !on)
    if (on) Box(Modifier.align(Alignment.BottomCenter).size(4.dp).background(look.accent, CircleShape))
}

private class Spark(val x: Float, val y: Float, val born: Long, val size: Float, val vx: Float, val vy: Float)

@Composable fun LyricsScreen() {
    val nav = LocalNav.current
    val context = LocalContext.current
    val song = model.current ?: return
    val lyrics = model.lyrics
    val style = model.lyricsLook
    val view = LocalView.current
    DisposableEffect(Unit) { lyrics.setOpen(true); view.keepScreenOn = true; onDispose { lyrics.setOpen(false); view.keepScreenOn = false } }
    val size = when (style.size) { "small" -> 21; "large" -> 30; else -> 24 }
    val (title, producers) = splitHeading(song, model.titles)
    Column(Modifier.fillMaxSize()) {
        if (style.cover) Row(Modifier.padding(21.dp, 0.dp, 21.dp, 14.dp), Arrangement.spacedBy(16.dp)) {
            Cover(song.era, model.coverFor(song.era, song), Modifier.size(112.dp), model.movingFor(song.era, song.artist))
            Column(Modifier.weight(1f).heightIn(min = 112.dp), Arrangement.spacedBy(5.dp, Alignment.CenterVertically)) {
                Text(title, style = type(20, 800))
                Text(listOf(producers, model.artistOf(song), song.era).filter { it.isNotEmpty() }.joinToString("\n"), color = look.muted, style = type(15, line = 20))
            }
            RoundBtn(R.drawable.i_close, "Close", size = 32.dp, drawing = 15.dp, tint = look.muted, ground = look.surfaceHigh) { nav.lyrics = false }
        } else SheetTop("Lyrics", close = { nav.lyrics = false })
        val timed = lyrics.timed
        Box(Modifier.weight(1f).fillMaxWidth()) {
            if (timed != null) key(timed) { TimedWords(timed, size) }
            else Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(20.dp, 8.dp, 20.dp, 48.dp), Arrangement.spacedBy(16.dp)) {
                if (lyrics.note.isNotEmpty()) Text(lyrics.note, color = look.muted)
                if (lyrics.credit.isNotEmpty()) Text(lyrics.credit, color = look.muted)
                lyrics.link?.let { MainButton("Open on Genius", quiet = true) { context.openWeb(it) } }
                if (lyrics.canRetry) MainButton("Try again", quiet = true) { lyrics.retry() }
                if (lyrics.plain.isNotEmpty()) SelectionContainer { Text(lyrics.plain, fontSize = (size * .74f).sp, lineHeight = (size * 1.15f).sp) }
            }
        }
        if (timed != null && lyrics.credit.isNotEmpty()) Text(lyrics.credit, Modifier.fillMaxWidth(), color = look.muted, style = Type.small, textAlign = androidx.compose.ui.text.style.TextAlign.Center)
        if (timed != null) Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp), Arrangement.Center, Alignment.CenterVertically) {
            TextButton({ lyrics.nudge(-0.5) }) { Text("Earlier") }
            Text(if (lyrics.shift == 0.0) "In time" else "${if (lyrics.shift > 0) "+" else ""}${lyrics.shift} s", color = look.muted, style = Type.small)
            TextButton({ lyrics.nudge(0.5) }) { Text("Later") }
        }
    }
}

/** The words light up letter by letter on the song's own clock; the line being sung stays in the middle. */
@Composable private fun TimedWords(timed: TimedLyrics, size: Int) {
    val context = LocalContext.current
    val still = remember { android.provider.Settings.Global.getFloat(context.contentResolver, android.provider.Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f }
    val style = model.lyricsLook
    val rows = timed.rows
    // a new page opens on the line being sung, not at the top
    val list = rememberLazyListState(remember { lyricLineAt(rows, model.lyrics.time).coerceAtLeast(0) })
    var gliding by remember { mutableStateOf(false) }
    val time = remember { mutableDoubleStateOf(model.lyrics.time) }
    val frame = remember { mutableLongStateOf(0L) }
    val current by remember { derivedStateOf { lyricLineAt(rows, time.doubleValue) } }
    // the page sets off a moment before the line does, so the line is in place when it starts
    val shown by remember { derivedStateOf { lyricLineAt(rows, time.doubleValue + .3).coerceAtLeast(0) } }
    val rests by remember { derivedStateOf { lyricRests(rows, current, time.doubleValue) } }
    val sparks = remember { mutableListOf<Spark>() }
    val tip = remember { mutableStateOf<Offset?>(null) }
    var page by remember { mutableStateOf<LayoutCoordinates?>(null) }
    LaunchedEffect(Unit) { while (true) withFrameNanos { frame.longValue = it / 1_000_000; time.doubleValue = model.lyrics.time } }

    // someone reading ahead is left alone for a few seconds
    val dragged by list.interactionSource.collectIsDraggedAsState()
    var touched by remember { mutableLongStateOf(0L) }
    LaunchedEffect(dragged) { if (dragged || gliding) touched = System.currentTimeMillis() }
    LaunchedEffect(shown) {
        if (dragged || System.currentTimeMillis() - touched < 4000) return@LaunchedEffect
        if (!gliding) snapshotFlow { list.layoutInfo.visibleItemsInfo.size }.first { it > 0 }
        val height = list.layoutInfo.viewportSize.height
        val line = list.layoutInfo.visibleItemsInfo.find { it.index == shown }
        val offset = -(height - (line?.size ?: 0)) / 2
        if (still || !gliding) { list.scrollToItem(shown, offset); gliding = true }
        else if (line == null) list.animateScrollToItem(shown, offset)
        else list.animateScrollBy((line.offset + offset).toFloat(), tween(600, easing = CubicBezierEasing(.33f, 1f, .68f, 1f)))
    }

    BoxWithConstraints(Modifier.fillMaxSize().onGloballyPositioned { page = it }) {
        LazyColumn(Modifier.fillMaxSize().testTag("words"), list, PaddingValues(20.dp, 12.dp, 20.dp, maxHeight / 2)) {
            itemsIndexed(rows) { i, row ->
                val now = i == current
                val lit = now && !rests
                val grown by animateFloatAsState(if (lit) 1.08f else 1f, if (still) snap() else tween(500, easing = CubicBezierEasing(.2f, .8f, .2f, 1f)), label = "line")
                Column(Modifier.fillMaxWidth().graphicsLayer { scaleX = grown; scaleY = grown; transformOrigin = TransformOrigin(0f, .5f) }.clickable(onClickLabel = "Skip to this line") { touched = 0; model.lyrics.skipTo(row) }.padding(vertical = 8.dp).semantics { selected = now }) {
                    if (row.main.isNotEmpty()) LyricWords(row, lit, i == current + 1, still, size, style.shimmer && !still, time, frame, { page }, tip)
                    if (row.adlibs.isNotEmpty()) Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(androidx.compose.ui.text.buildAnnotatedString {
                            row.adlibs.forEachIndexed { n, adlib ->
                                val said by remember(row, lit) { derivedStateOf { lit && adlib.t <= time.doubleValue } }
                                if (n > 0) append(" ")
                                pushStyle(androidx.compose.ui.text.SpanStyle(color = if (said) look.accent else look.dim, fontWeight = FontWeight.Medium)); append(adlib.text); pop()
                            }
                        }, fontSize = (size * .66f).sp, lineHeight = (size * .9f).sp)
                    }
                }
            }
        }
        if (style.sparks && !still) Canvas(Modifier.fillMaxSize()) {
            val at = frame.longValue
            val from = tip.value
            if (from != null && model.playing && at - (sparks.lastOrNull()?.born ?: 0) > 50)
                sparks += Spark(from.x, from.y, at, (.9f + Random.nextFloat() * .9f) * density, (Random.nextFloat() - .6f) * 60 * density, (-50 - Random.nextFloat() * 50) * density)
            sparks.removeAll { spark ->
                val age = (at - spark.born) / 1000f
                val y = spark.y + spark.vy * age + 260 * density * age * age
                if (y <= this.size.height) drawCircle(Color.White, spark.size, Offset(spark.x + spark.vx * age, y), (.85f + .15f * sin(at / 30f + spark.born)).coerceIn(0f, 1f))
                y > this.size.height
            }
        }
    }
}

@Composable private fun LyricWords(row: LyricRow, lit: Boolean, next: Boolean, still: Boolean, size: Int, shimmer: Boolean, time: State<Double>, frame: State<Long>, page: () -> LayoutCoordinates?, tip: MutableState<Offset?>) {
    var layout by remember { mutableStateOf<TextLayoutResult?>(null) }
    var place by remember { mutableStateOf<LayoutCoordinates?>(null) }
    val bright = look.accent
    val glint = look.text
    // the light is there at once and fades when the line is over
    val glow by animateFloatAsState(if (lit) 1f else 0f, if (lit || still) snap() else tween(500, easing = LinearOutSlowInEasing), label = "light")
    val rest by animateColorAsState(if (lit || next) look.muted else look.dim, if (still) snap() else tween(500, easing = LinearOutSlowInEasing), label = "words")
    if (lit) DisposableEffect(row) { onDispose { tip.value = null } }
    Text(row.main, Modifier.fillMaxWidth(.92f).onGloballyPositioned { place = it }.drawWithContent {
        drawContent()
        val text = layout ?: return@drawWithContent
        if (glow == 0f) return@drawWithContent
        val letters = lyricLetters(row, time.value).toFloat().coerceIn(0f, row.main.length.toFloat())
        val whole = letters.toInt()
        val line = text.getLineForOffset(whole.coerceAtMost((row.main.length - 1).coerceAtLeast(0)))
        val from = text.getHorizontalPosition(whole, true)
        val to = if (whole < row.main.length && text.getLineForOffset(whole + 1) == line) text.getHorizontalPosition(whole + 1, true) else text.getLineRight(line)
        val x = if (whole >= row.main.length) text.getLineRight(line) else from + (to - from) * (letters - whole)
        val brush = if (!shimmer) SolidColor(bright) else {
            val wide = this.size.width * .5f
            val slide = (frame.value % 1600) / 1600f * (this.size.width + wide * 2) - wide
            Brush.linearGradient(0f to bright, .5f to glint, 1f to bright, start = Offset(slide - wide / 2, 0f), end = Offset(slide + wide / 2, wide / 4))
        }
        if (line > 0) clipRect(bottom = text.getLineTop(line)) { drawText(text, brush, alpha = glow) }
        clipRect(top = text.getLineTop(line), right = x, bottom = text.getLineBottom(line)) { drawText(text, brush, alpha = glow) }
        val spot = if (letters < row.main.length && letters > 0) page()?.takeIf { it.isAttached }?.let { p -> place?.takeIf { it.isAttached }?.let { p.localPositionOf(it, Offset(x, text.getLineTop(line) + size * .2f * density)) } } else null
        if (lit && tip.value != spot) tip.value = spot
    }, color = rest, fontSize = size.sp, lineHeight = (size * 1.28f).sp, fontWeight = FontWeight.Bold, onTextLayout = { layout = it })
}

/** Drag by the handle to change the order; screen readers get "Move up" and "Move down" instead. */
@Composable fun DragHandle(list: LazyListState, key: Any, name: String, offset: MutableFloatState, move: (Int) -> Unit) {
    val moveNow by rememberUpdatedState(move)
    Box(Modifier.size(34.dp, 44.dp).semantics {
        contentDescription = "Move $name"
        customActions = listOf(CustomAccessibilityAction("Move up") { moveNow(-1); true }, CustomAccessibilityAction("Move down") { moveNow(1); true })
    }.pointerInput(key) {
        detectVerticalDragGestures(onDragEnd = { offset.floatValue = 0f }, onDragCancel = { offset.floatValue = 0f }) { change, by ->
            change.consume()
            offset.floatValue += by
            val tall = list.layoutInfo.visibleItemsInfo.find { it.key == key }?.size?.toFloat()?.coerceAtMost(66.dp.toPx()) ?: return@detectVerticalDragGestures // without the heading some rows carry
            if (abs(offset.floatValue) > tall * .6f) {
                val way = if (offset.floatValue > 0) 1 else -1
                moveNow(way)
                offset.floatValue -= way * tall
            }
        }
    }, Alignment.Center) { Pic(R.drawable.i_drag, 16.dp, look.muted) }
}
fun Modifier.dragged(offset: MutableFloatState) = zIndex(if (offset.floatValue != 0f) 1f else 0f).graphicsLayer { translationY = offset.floatValue }

@Composable fun QueueScreen() {
    val nav = LocalNav.current
    val list = rememberLazyListState()
    val items = model.upNext
    @Composable fun Head(text: String, modifier: Modifier = Modifier, end: @Composable () -> Unit = {}) = Row(modifier.padding(horizontal = 21.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
        Text(text.uppercase(), Modifier.weight(1f), look.muted, style = type(12, 800, .9), maxLines = 1, overflow = TextOverflow.Ellipsis)
        end()
    }
    @Composable fun Note(text: String) = Text(text, color = look.dim, style = type(11, 600), maxLines = 1)
    Column {
        SheetTop("Up next", close = { nav.queue = false })
        LazyColumn(Modifier.fillMaxSize().testTag("queue"), list, PaddingValues(bottom = 24.dp)) {
            model.current?.let { song ->
                item("heading") { Head("Now playing", Modifier.padding(top = 4.dp)) }
                item("now") { SongRow(song, cover = true, showEra = true, end = {}) { } }
            }
            if (items.isEmpty()) item("none") { EmptyNote("Nothing up next.") }
            itemsIndexed(items, { _, item -> item.song.key }) { i, item ->
                val offset = remember { mutableFloatStateOf(0f) }
                Column(Modifier.dragged(offset).background(look.sheet)) {
                    if (i == 0 || items[i - 1].origin != item.origin) {
                        val space = Modifier.padding(top = 16.dp, bottom = 6.dp)
                        when (item.origin) {
                            PlayQueue.Origin.MANUAL -> Head("Next in queue", space) { LinkBtn("Clear") { model.clearManual() } }
                            PlayQueue.Origin.PLAYLIST -> Head("Next from ${model.source}", space) { Note(if (model.shuffle) "Shuffled" else "In order") }
                            PlayQueue.Origin.AUTO -> Head("Autoplay", space) { Note(if (!model.shuffle) "Next in order" else if (model.mixing.isEmpty()) "Shuffled from ${model.source}" else "Shuffled from your mix") }
                        }
                    }
                    SongRow(item.song, cover = true, showEra = true, start = {
                        DragHandle(list, item.song.key, item.song.name, offset) { by -> model.upNext.indexOfFirst { it.song.key == item.song.key }.let { at -> if (at >= 0 && at + by in model.upNext.indices) model.moveInQueue(at, at + by) } }
                    }, end = {
                        if (i > 0) { RoundBtn(R.drawable.i_play_next, "Play next", drawing = 18.dp, tint = look.muted) { model.playNext(item.song) }; Spacer(Modifier.width(6.dp)) }
                        RoundBtn(R.drawable.i_remove, "Remove from the queue", drawing = 15.dp, tint = look.muted) { model.removeAt(i) }
                    }) { model.playAt(i) }
                }
            }
        }
    }
}
