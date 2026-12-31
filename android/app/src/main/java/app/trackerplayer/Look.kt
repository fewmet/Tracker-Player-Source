package app.trackerplayer

import android.graphics.SurfaceTexture
import android.provider.Settings
import android.view.Surface
import android.view.TextureView
import androidx.annotation.OptIn
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.*
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.*
import androidx.compose.ui.viewinterop.AndroidView
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer
import app.trackerplayer.core.*
import coil3.compose.AsyncImage
import kotlinx.coroutines.*
import okhttp3.Request
import java.io.File
import java.io.IOException

@Immutable class Palette(val bg: Color, val sheet: Color, val accent: Color, val bright: Color, val text: Color, val ink: Color, val raised: Color,
    /** The windows over the page and the small player. */
    val chrome: Color, val dialog: Color,
    /** Whether the listener's own colours are on. */
    own: Boolean = false) {
    val muted = text.copy(alpha = if (own) 0.66f else 0.58f)
    val line = if (own) text.copy(alpha = 0.11f) else Color.White.copy(alpha = 0.10f)
    // the site's --dim, --hair, --surface and --surface-hi
    val dim = text.copy(alpha = if (own) 0.5f else 0.36f)
    val hair = line
    val surface = if (own) text.copy(alpha = 0.07f) else Color.White.copy(alpha = 0.07f)
    val surfaceHigh = if (own) text.copy(alpha = 0.13f) else Color.White.copy(alpha = 0.12f)
    val soft = accent.copy(alpha = if (own) 0.17f else 0.16f)
}
private fun palette(vararg c: Long) = Palette(Color(c[0]), Color(c[1]), Color(c[2]), Color(c[3]), Color(c[4]), Color(c[5]), Color(c[6]), Color(c[7]), Color(c[8]))
// the site's own colours for each artist
private val PALETTES = mapOf(
    "green" to palette(0xFF050906, 0xFF101610, 0xFF4CE364, 0xFF6BFF7C, 0xFFF4FFF6, 0xFF04140A, 0xFF1A211B, 0xFF0A100B, 0xFF262D27),
    "mono" to palette(0xFF080808, 0xFF121212, 0xFFC9C9C9, 0xFFFFFFFF, 0xFFF2F2F2, 0xFF0A0A0A, 0xFF1A1A1A, 0xFF0B0B0B, 0xFF222222),
    "violet" to palette(0xFF0A0710, 0xFF141021, 0xFFC08CFF, 0xFFE0C4FF, 0xFFF6F0FF, 0xFF12061F, 0xFF1E162C, 0xFF0E0A16, 0xFF2C223C),
    "crimson" to palette(0xFF0C0505, 0xFF160A0A, 0xFFFF5A5F, 0xFFFF8A8E, 0xFFFFF2F2, 0xFF1A0304, 0xFF221010, 0xFF100808, 0xFF301A1A),
    "amber" to palette(0xFF0D0A04, 0xFF171208, 0xFFFFB32E, 0xFFFFCD6B, 0xFFFFF8EC, 0xFF1C1200, 0xFF241C0E, 0xFF120E06, 0xFF322816),
    "ice" to palette(0xFF04090D, 0xFF0C151B, 0xFF5CC8FF, 0xFF9ADCFF, 0xFFEEF8FF, 0xFF03151F, 0xFF16222C, 0xFF0A1218, 0xFF20303C),
    "sand" to palette(0xFF0B0906, 0xFF161310, 0xFFD9C39A, 0xFFF0E2C4, 0xFFF8F3EA, 0xFF171208, 0xFF28231C, 0xFF14110D, 0xFF363028),
    "indigo" to palette(0xFF06070F, 0xFF101324, 0xFF8E9BFF, 0xFFBCC4FF, 0xFFEEF0FF, 0xFF080B1C, 0xFF1C2036, 0xFF0E101E, 0xFF282C44),
    "aqua" to palette(0xFF030B0B, 0xFF0B1717, 0xFF4FE0D0, 0xFF8EF0E5, 0xFFEEFFFC, 0xFF02201C, 0xFF142624, 0xFF081414, 0xFF1E3432),
    "magenta" to palette(0xFF0C0610, 0xFF180C1E, 0xFFF45CE0, 0xFFFF9BEE, 0xFFFDEFFF, 0xFF2C0526, 0xFF2A1432, 0xFF150B1B, 0xFF3A1C44),
    "copper" to palette(0xFF0D0705, 0xFF1A100B, 0xFFFF8A3D, 0xFFFFB07A, 0xFFFFF3EA, 0xFF2A1004, 0xFF2C180E, 0xFF160D09, 0xFF3C2214),
    "rose" to palette(0xFF0D0509, 0xFF1A0D13, 0xFFFF6F9C, 0xFFFFA3BF, 0xFFFFF0F4, 0xFF2A0713, 0xFF2A141E, 0xFF160A10, 0xFF3A1C28),
)

/** The listener's theme, or else the colours of the tracker. */
fun paletteNow() = design.look.colors?.let(::paletteOf) ?: paletteFor(model.artist)
fun paletteOf(picked: DesignColors): Palette {
    val c = readable(picked)
    return Palette(paint(c.bg), paint(c.panel), paint(c.accent), paint(blend(c.accent, "#ffffff", .35)), paint(c.text), paint(inkOn(c.accent)), paint(blend(c.panel, c.text, .08)), paint(blend(c.bg, c.panel, .6)), paint(blend(c.panel, c.text, .12)), true)
}
fun paletteFor(artist: Artist?): Palette {
    val hex = artist?.accent?.removePrefix("#")?.takeIf { it.length == 6 }?.toLongOrNull(16) ?: return PALETTES[artist?.theme] ?: PALETTES.getValue("green")
    val hsl = FloatArray(3).also { androidx.core.graphics.ColorUtils.colorToHSL((0xFF000000 or hex).toInt(), it) }
    val sat = hsl[1].coerceIn(0.35f, 0.9f)
    fun tone(s: Float, l: Float) = Color.hsl(hsl[0], s, l)
    fun tint(part: Int, g: Int, b: Int) = Color(Math.round(hsl[0] / part), g, b)
    return Palette(tone(minOf(sat, .45f), .045f), tone(minOf(sat, .40f), .09f), Color(0xFF000000 or hex), tone(sat, .78f), tone(.6f, .97f), tone(sat, .09f), tint(10, 22, 40), tint(16, 11, 20), tint(8, 30, 54))
}

val LocalPalette = staticCompositionLocalOf { PALETTES.getValue("green") }
val look: Palette @Composable @ReadOnlyComposable get() = LocalPalette.current

object Type {
    val page get() = TextStyle(fontFamily = design.font, fontSize = 28.sp, lineHeight = 34.sp, fontWeight = FontWeight.Bold)
    val head get() = TextStyle(fontFamily = design.font, fontSize = 20.sp, lineHeight = 26.sp, fontWeight = FontWeight.Bold)
    val row get() = TextStyle(fontFamily = design.font, fontSize = 16.sp, lineHeight = 21.sp, fontWeight = FontWeight.Medium)
    val body get() = TextStyle(fontFamily = design.font, fontSize = 16.sp, lineHeight = 23.sp)
    val small get() = TextStyle(fontFamily = design.font, fontSize = 14.sp, lineHeight = 19.sp)
}

@Composable fun Look(palette: Palette, content: @Composable () -> Unit) = CompositionLocalProvider(LocalPalette provides palette) {
    MaterialTheme(darkColorScheme(primary = palette.accent, onPrimary = palette.ink, background = palette.bg, onBackground = palette.text, surface = palette.sheet, onSurface = palette.text,
        surfaceContainerLow = palette.sheet, surfaceContainerHigh = palette.raised, surfaceContainerHighest = palette.raised, onSurfaceVariant = palette.muted, outline = palette.muted,
        outlineVariant = palette.line, secondaryContainer = palette.soft, onSecondaryContainer = palette.text), content = { CompositionLocalProvider(LocalContentColor provides palette.text, LocalTextStyle provides Type.body, content = content) })
}

@Composable fun MainButton(text: String, modifier: Modifier = Modifier, enabled: Boolean = true, quiet: Boolean = false, ground: Color = if (quiet) look.hair else look.accent, ink: Color = if (quiet) look.text else look.ink, onClick: () -> Unit) =
    Box(modifier.press(enabled = enabled, onClick = onClick).alpha(if (enabled) 1f else .45f).heightIn(min = 46.dp).background(ground, RoundedCornerShape(12.dp)).padding(horizontal = 16.dp), Alignment.Center) { Text(text, color = ink, style = type(16, 700, -.2), maxLines = 1) }

/** A picture for eras nobody has a cover for: the era's name on its own colour. */
@Composable private fun NameCover(era: String) {
    val hue = remember(era) { (era.lowercase().fold(0) { hash, c -> hash * 31 + c.code } and 0x7fffffff) % 360 }
    BoxWithConstraints(Modifier.fillMaxSize().background(Color.hsl(hue.toFloat(), .42f, .22f)), Alignment.Center) {
        if (maxWidth > 90.dp) Text(era, Modifier.padding(12.dp), Color.hsl(hue.toFloat(), .5f, .9f), fontSize = (maxWidth.value / 9).sp, lineHeight = (maxWidth.value / 7.6).sp, fontWeight = FontWeight.Bold, textAlign = TextAlign.Center, maxLines = 4, overflow = TextOverflow.Ellipsis)
    }
}

@Composable fun Cover(era: String, url: String, modifier: Modifier = Modifier, moving: String = "", corner: Dp = 10.dp, playVideo: Boolean = true, large: Boolean = false) {
    Box(modifier.aspectRatio(1f).clip(RoundedCornerShape(corner)).background(look.raised)) {
        var missing by remember(url, model.online) { mutableStateOf(url.isEmpty()) }
        var shown by remember(url, large, model.online) { mutableStateOf(if (large) largeCover(url) else url) }
        if (missing) NameCover(era)
        else AsyncImage(model.downloads.cover(shown) ?: Site.address(shown), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop, onError = { if (shown != url) shown = url else missing = true })
        if (moving.isNotEmpty()) MovingCover(moving, playVideo)
    }
}

/** Downloads a moving cover once; null while the site is still making it. */
private suspend fun movingFile(context: android.content.Context, address: String): File? = withContext(Dispatchers.IO) {
    val file = File(File(context.cacheDir, "moving").apply { mkdirs() }, address.hashCode().toUInt().toString(16) + address.length + ".mp4")
    if (file.exists()) return@withContext file
    repeat(40) {
        try {
            model.site.http.newCall(Request.Builder().url(Site.address(address)).build()).execute().use { reply ->
                if (reply.code == 200) {
                    val half = File.createTempFile("half", null, file.parentFile)
                    half.outputStream().use { out -> reply.body.byteStream().copyTo(out) }
                    half.renameTo(file)
                    return@withContext file
                }
                if (reply.code != 202) return@withContext null
            }
        } catch (err: IOException) { }
        delay(3000)
    }
    null
}

/** Plays over the still picture once it is there. Every one on screen moves, and stops when it leaves the screen. */
@OptIn(UnstableApi::class)
@Composable private fun MovingCover(address: String, play: Boolean) {
    val context = LocalContext.current
    val still = remember { Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f }
    if (still) return
    val file by produceState<File?>(null, address) { value = movingFile(context, address) }
    val ready = file ?: return
    var shown by remember(ready) { mutableStateOf(false) }
    val player = remember(ready) {
        ExoPlayer.Builder(context).build().apply {
            setMediaItem(MediaItem.fromUri(android.net.Uri.fromFile(ready)))
            repeatMode = Player.REPEAT_MODE_ONE
            volume = 0f
            trackSelectionParameters = trackSelectionParameters.buildUpon().setTrackTypeDisabled(androidx.media3.common.C.TRACK_TYPE_AUDIO, true).build()
            addListener(object : Player.Listener {
                override fun onRenderedFirstFrame() { shown = true }
                override fun onPlayerError(error: androidx.media3.common.PlaybackException) { shown = false }
            })
            prepare()
        }
    }
    val inFront by androidx.lifecycle.compose.LocalLifecycleOwner.current.lifecycle.currentStateFlow.collectAsState()
    LaunchedEffect(player, play, inFront) { player.playWhenReady = play && inFront.isAtLeast(androidx.lifecycle.Lifecycle.State.STARTED) }
    DisposableEffect(player) { onDispose { player.release() } }
    AndroidView({ TextureView(it).apply { isOpaque = false } }, Modifier.fillMaxSize().alpha(if (shown) 1f else 0f), update = { player.setVideoTextureView(it) })
}

private val TAGS = mapOf("snippet" to 0xFFFF6B6B, "partial" to 0xFFF2C14E, "beat only" to 0xFFB9A8F2, "tagged" to 0xFF8FD46F, "full" to 0xFF5FCBE0, "og file" to 0xFF4FE39A, "confirmed" to 0xFFD4D4D4, "rumored" to 0xFFA8A8A8, "conflicting sources" to 0xFF8A8A8A)
@Composable fun tagColor(text: String) = TAGS[text.lowercase()]?.let { Color(it) } ?: look.muted

@Composable fun EmptyNote(text: String, modifier: Modifier = Modifier, action: String? = null, onAction: () -> Unit = {}) =
    Column(modifier.fillMaxWidth().padding(24.dp, 34.dp), Arrangement.spacedBy(16.dp), Alignment.CenterHorizontally) {
        Text(text, color = look.dim, textAlign = TextAlign.Center, style = type(14, 600, line = 20))
        if (action != null) MainButton(action, quiet = true, onClick = onAction)
    }
