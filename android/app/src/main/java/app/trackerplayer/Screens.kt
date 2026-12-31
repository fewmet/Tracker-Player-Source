package app.trackerplayer

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.lazy.grid.*
import androidx.compose.foundation.shape.*
import androidx.compose.material3.*
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.*
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.layout
import androidx.compose.ui.semantics.*
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import app.trackerplayer.core.*

fun count(n: Int, what: String) = "%,d $what${if (n == 1) "" else "s"}".format(n)

@Composable fun SectionTabs(modifier: Modifier = Modifier) {
    val artist = model.artist ?: return
    if (artist.tabs.size < 2) return
    LazyRow(modifier, contentPadding = PaddingValues(horizontal = 21.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        items(artist.tabs, { it.key }) { tab -> val on = tab.key == model.section; Chip(tab.name, on) { if (!on) model.open(artist, tab.key) } }
    }
}

@Composable fun PlayRow(play: () -> Unit, shuffle: () -> Unit, enabled: Boolean = true, all: String = "") = Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
    Pill("Play$all", R.drawable.i_play, Modifier.testTag("play-all"), strong = true, enabled = enabled, onClick = play)
    Pill("Shuffle$all", R.drawable.i_shuffle, Modifier.testTag("shuffle-all"), enabled = enabled, onClick = shuffle)
}

@Composable private fun yearAndCount(era: Era): AnnotatedString {
    val accent = look.accent
    return buildAnnotatedString {
        if (era.year > 0) { withStyle(SpanStyle(color = accent, fontWeight = FontWeight.Bold)) { append("${era.year}") }; append(" · ") }
        append(era.countText)
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable fun ErasScreen() {
    val nav = LocalNav.current
    val grid = rememberLazyGridState() // stays where it was scrolled to
    val open = nav.era?.let { name -> model.eras.find { it.name == name } }
    if (nav.era != null) {
        if (open != null) EraScreen(open) else if (model.loading) Loading() else EmptyNote("This era isn't in ${model.artist?.name ?: "this tracker"} right now.", action = "All eras") { nav.era = null }
        return
    }
    var picking by remember(nav.open, model.artist?.key) { mutableStateOf(false) }
    val picked = model.pickedEras.count { name -> model.eras.any { it.name == name } }
    val visible = nav.open && !nav.lyrics && !nav.queue && !nav.settings
    PullToRefreshBox(model.loading && model.eras.isNotEmpty(), { model.load() }, Modifier.fillMaxSize()) {
        LazyVerticalGrid(GridCells.Adaptive(150.dp), Modifier.fillMaxSize().testTag("eras"), grid, PaddingValues(21.dp, 0.dp, 21.dp, if (picking) 80.dp else 20.dp), horizontalArrangement = Arrangement.spacedBy(15.dp)) {
            item("top", { GridItemSpan(maxLineSpan) }) {
                Column {
                    SheetTop("Eras", if (model.eras.isEmpty()) "" else "${count(model.eras.size, "era")} · ${count(model.visible.count(model.rules::playable), "song")}", side = 0.dp, close = { nav.open = false })
                    SectionTabs(Modifier.wide(21.dp))
                    if (model.eras.isNotEmpty()) Box(Modifier.padding(top = 12.dp, bottom = 18.dp)) {
                        if (picking) PickBar(picked, model.eras.size, all = { model.pickedEras = model.eras.map { it.name }.toSet() }, clear = { model.pickedEras = emptySet() }, cancel = { picking = false })
                        else Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) { PlayRow({ model.playAll(null, false) }, { model.playAll(null, true) }, all = " all"); Pill("Pick eras", null, Modifier.testTag("pick-eras")) { picking = true } }
                    }
                }
            }
            if (model.eras.isEmpty()) {
                if (model.problem != null) item(span = { GridItemSpan(maxLineSpan) }) { EmptyNote(model.problem!!, action = "Try again") { model.load() } }
                else if (model.loading) items(8) { Box(Modifier.padding(top = 20.dp, bottom = 44.dp).fillMaxWidth().aspectRatio(1f).background(look.surface, RoundedCornerShape(6.dp))) }
                else item(span = { GridItemSpan(maxLineSpan) }) { EmptyNote(if (model.songs.isEmpty()) "Nothing here yet." else "Nothing here with what you chose to hide.") }
                return@LazyVerticalGrid
            }
            items(model.eras, { it.name }) { era ->
                val on = era.name in model.pickedEras
                val tap = if (picking) Modifier.press(role = Role.Checkbox) { model.pickedEras = if (on) model.pickedEras - era.name else model.pickedEras + era.name }.semantics { toggleableState = ToggleableState(on) } else Modifier.press { nav.era = era.name }
                Column(tap.testTag("era").padding(bottom = 20.dp), Arrangement.spacedBy(1.dp)) {
                    Box {
                        Cover(era.name, model.coverFor(era.name, era.songs[0]), Modifier.fillMaxWidth().alpha(if (picking && !on) .55f else 1f).shadow(9.dp, RoundedCornerShape(6.dp)), model.movingFor(era.name, null), 6.dp, playVideo = visible)
                        if (picking) Box(Modifier.align(Alignment.TopEnd).padding(8.dp).size(26.dp).background(if (on) look.accent else Color.Black.copy(alpha = .55f), RoundedCornerShape(8.dp)).border(2.dp, if (on) look.accent else Color.White, RoundedCornerShape(8.dp)), Alignment.Center) { if (on) Pic(R.drawable.i_check, 16.dp, look.ink) }
                    }
                    Text(era.name, Modifier.padding(top = 8.dp), style = type(14, 500, -.2), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(yearAndCount(era), color = look.muted, style = type(12.5), maxLines = 1)
                }
            }
            val credits = model.artist?.credits.orEmpty()
            if (credits.isNotEmpty()) item("credits", { GridItemSpan(maxLineSpan) }) { Text("Maintained by: $credits", color = look.dim, style = type(12.5)) }
        }
        if (picking) GoBtn(if (picked == 0) "Shuffle" else "Shuffle ${count(picked, "era")}", model.visible.any { it.era in model.pickedEras && model.rules.playable(it) }, Modifier.align(Alignment.BottomCenter).padding(21.dp, 14.dp).testTag("shuffle-picked")) { picking = false; model.shufflePicked() }
    }
}
/** Lets a row reach past the margins of the page it is on. */
private fun Modifier.wide(by: androidx.compose.ui.unit.Dp) = layout { what, room ->
    val more = by.roundToPx()
    val placed = what.measure(room.copy(maxWidth = room.maxWidth + more * 2))
    layout(room.maxWidth, placed.height) { placed.place(-more, 0) }
}

@Composable private fun Loading() = Box(Modifier.fillMaxSize(), Alignment.Center) { CircularProgressIndicator() }

@Composable private fun EraScreen(era: Era) {
    val nav = LocalNav.current
    val playable = remember(era, model.rules) { era.songs.count(model.rules::playable) }
    val songs = remember(era, model.eraSort) { model.eraSort.sorted(era.songs) }
    LazyColumn(Modifier.fillMaxSize().testTag("songs"), contentPadding = PaddingValues(bottom = 24.dp)) {
        item("top") {
            SheetTop(era.name, model.artist?.tabs?.find { it.key == model.section }?.name ?: "", "Eras" to { nav.era = null }, close = { nav.open = false })
            Row(Modifier.padding(21.dp, 0.dp, 21.dp, 12.dp), Arrangement.spacedBy(18.dp), Alignment.CenterVertically) {
                Cover(era.name, model.coverFor(era.name, era.songs[0]), Modifier.size(136.dp).shadow(20.dp, RoundedCornerShape(8.dp)), model.movingFor(era.name, null), 8.dp, playVideo = nav.open && !nav.lyrics && !nav.queue && !nav.settings)
                Column(Modifier.weight(1f), Arrangement.spacedBy(12.dp)) {
                    Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
                        Text(yearAndCount(era), color = look.muted, style = type(13, 500))
                        if (era.more > 0) Text("${era.more} more from this era", color = look.muted, style = type(13, 500))
                        if (playable < era.songs.size) Text("$playable playable", color = look.muted, style = type(13, 500))
                    }
                    PlayRow({ model.playAll(era.name, false) }, { model.playAll(era.name, true) }, playable > 0)
                }
            }
            if (songs.size > 1) Choice("Sort songs", EraSort.entries.map { it.key to it.label }, Modifier.padding(start = 21.dp, bottom = 12.dp).testTag("sort"), model::sortEra) {
                Row(Modifier.height(33.dp).background(look.surface, CircleShape).border(1.dp, look.hair, CircleShape).padding(horizontal = 13.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) { Text(model.eraSort.label, style = type(12.5, 600), maxLines = 1); Pic(R.drawable.i_down, 12.dp, look.dim) }
            }
        }
        itemsIndexed(songs, { i, song -> "$i${song.key}" }, { _, _ -> 1 }) { i, song ->
            if (model.eraSort == EraSort.TRACKER && era.more > 0 && i > 0 && !song.onAlbum && songs[i - 1].onAlbum) Text("Also from this era", Modifier.padding(21.dp, 20.dp, 21.dp, 8.dp), style = type(16, 700))
            SongRow(song, number = i + 1) { model.playInEra(era.name, song) }
        }
    }
}

/** One song, in the site's two lines. */
@Composable fun SongRow(song: Song, number: Int? = null, cover: Boolean = false, showEra: Boolean = false, playlist: Playlist? = null, start: @Composable () -> Unit = {}, end: (@Composable () -> Unit)? = null, onPlay: () -> Unit) {
    val nav = LocalNav.current
    val context = LocalContext.current
    val now = model.current == song
    val playable = model.rules.playable(song)
    val opens = song.streamingOnly && song.originalLink.startsWith("http")
    val (title, credits) = remember(song, model.titles) { listTitle(song, model.titles) }
    Row(Modifier.fillMaxWidth().combinedClickable(onLongClick = { nav.sheet = Sheet.SongMenu(song, playlist) }) {
        if (playable) onPlay() else if (opens) context.openWeb(song.originalLink) else model.say("${songHeading(song, model.titles)} is marked ${song.unavailable.ifEmpty { "hidden" }}: there is no audio to play.")
    }.testTag("song").padding(start = 21.dp).line(.05f).padding(end = 16.dp), verticalAlignment = Alignment.CenterVertically) {
        start()
        if (cover) Cover(song.era, model.coverFor(song.era, song), Modifier.padding(vertical = 8.5.dp).size(46.dp), corner = 6.dp)
        else if (number != null) Text("$number", Modifier.widthIn(min = 22.dp), if (now) look.accent else look.dim, style = type(14, 500).copy(fontFeatureSettings = "tnum"))
        Column(Modifier.weight(1f).padding(start = 12.dp, top = 8.5.dp, bottom = 8.5.dp).alpha(if (playable || opens) 1f else .55f), Arrangement.spacedBy(3.dp)) {
            Text(if (credits.isEmpty()) title else "$title $credits", color = if (now) look.accent else look.text, style = type(15, 500, -.2), maxLines = 1, overflow = TextOverflow.Ellipsis)
            SongFacts(song, showEra)
        }
        if (model.downloads.has(song)) Pic(R.drawable.i_get_app, 13.dp, look.accent, "Downloaded", slot = null)
        if (!playable && !opens && song.unavailable.isNotEmpty()) Text(song.unavailable.uppercase(), Modifier.border(1.dp, look.hair, CircleShape).padding(8.dp, 3.dp), look.dim, style = type(10, 800, .6), maxLines = 1)
        if (end != null) end() else Box(Modifier.press { nav.sheet = Sheet.SongMenu(song, playlist) }.size(44.dp), Alignment.Center) { Pic(R.drawable.i_more, 18.dp, look.muted, "More for ${songHeading(song, model.titles)}") }
    }
}

@Composable fun SongFacts(song: Song, showEra: Boolean) = Row(Modifier.height(18.dp), Arrangement.spacedBy(7.dp), Alignment.CenterVertically) {
    val tag = song.portion
    val color = tagColor(tag)
    val from = if (song.artist.isNotEmpty() && song.artist != model.artist?.key) song.artistName else ""
    val dim = look.dim
    if (from.isNotEmpty()) Text(buildAnnotatedString { append(from); withStyle(SpanStyle(color = dim)) { append(" ·") } }, color = look.muted, style = type(12.5), maxLines = 1)
    if (tag.isNotEmpty()) Box(Modifier.height(16.dp).background(color.copy(alpha = .16f), RoundedCornerShape(5.dp)).padding(horizontal = 6.dp), Alignment.Center) { Text(tag.uppercase(), color = color, style = type(10.5, 800, .3, 13), maxLines = 1) }
    // the file's own length for the song that is on, like the site
    val length = if (model.seconds > 0 && model.current?.key == song.key) clock(model.seconds) else song.length.ifEmpty { "?:??" }
    val accent = look.accent
    Text(buildAnnotatedString {
        fun dot() { if (this.length > 0) withStyle(SpanStyle(color = dim)) { append(" · ") } }
        listOf(if (showEra) song.era else "", length, song.quality).filter { it.isNotEmpty() }.forEach { dot(); append(it) }
        if (song.date.isNotEmpty()) { dot(); withStyle(SpanStyle(color = accent, fontWeight = FontWeight.SemiBold)) { append(song.date) } }
    }, color = look.muted, style = type(12.5), maxLines = 1, overflow = TextOverflow.Ellipsis)
}
