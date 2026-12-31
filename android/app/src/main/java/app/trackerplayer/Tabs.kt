package app.trackerplayer

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.shape.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.*
import androidx.compose.ui.graphics.*
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.*
import kotlinx.coroutines.launch
import app.trackerplayer.core.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.*

// The sheets behind the tabs, other than the eras. Sizes are the site's (site-look/look.txt).

/** A choice from a list, behind whatever [button] draws. */
@Composable fun Choice(label: String, choices: List<Pair<String, String>>, modifier: Modifier = Modifier, pick: (String) -> Unit, button: @Composable () -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box(modifier) {
        Box(Modifier.press(label, role = Role.DropdownList) { open = true }) { button() }
        DropdownMenu(open, { open = false }, containerColor = look.dialog, shape = RoundedCornerShape(14.dp)) { choices.forEach { (id, name) -> DropdownMenuItem({ Text(name, style = type(15, 500)) }, { open = false; pick(id) }) } }
    }
}

@Composable fun SearchScreen() {
    val nav = LocalNav.current
    var query by rememberSaveable { mutableStateOf("") }
    var era by rememberSaveable { mutableStateOf("all") }
    val keyboard = LocalSoftwareKeyboardController.current
    val songs = model.visible
    val eras = model.eras
    if (era != "all" && eras.isNotEmpty() && eras.none { it.name == era }) era = "all"
    val found by produceState<List<Song>?>(null, query, songs, era) {
        if (query.isBlank() && era == "all") { value = null; return@produceState }
        delay(60)
        value = withContext(Dispatchers.Default) { (if (query.isBlank()) songs else searchSongs(query, songs)).filter { era == "all" || it.era == era } }
    }
    Column {
        SheetTop("Search", close = { nav.open = false })
        Field(query, "Songs, eras, producers", Modifier.padding(horizontal = 21.dp).testTag("search"), icon = R.drawable.i_search, height = 42.dp, onDone = { keyboard?.hide() }) { query = it }
        Row(Modifier.padding(vertical = 8.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Box(Modifier.weight(1f)) { SectionTabs() }
            if (eras.size > 1) Choice("Era", listOf("all" to "All eras") + eras.map { it.name to it.name }, Modifier.padding(end = 21.dp), { era = it }) {
                Row(Modifier.size(175.dp, 33.dp).background(look.surface, CircleShape).border(1.dp, look.hair, CircleShape).padding(horizontal = 13.dp), verticalAlignment = Alignment.CenterVertically) { Text(if (era == "all") "All eras" else era, Modifier.weight(1f), style = type(12.5, 600), maxLines = 1, overflow = TextOverflow.Ellipsis); Pic(R.drawable.i_down, 12.dp, look.dim) }
            }
        }
        val list = found
        if (list == null) EmptyNote(if (songs.isEmpty() && model.loading) "Loading the tracker…" else "Search ${count(songs.size, "song")} by title, era or notes.")
        else if (list.isEmpty()) EmptyNote("No songs found.")
        else LazyColumn(Modifier.fillMaxSize().testTag("songs"), contentPadding = PaddingValues(bottom = 24.dp)) {
            itemsIndexed(list.take(250), { i, song -> "$i${song.key}" }, { _, _ -> 1 }) { _, song -> SongRow(song, cover = true, showEra = true) { keyboard?.hide(); model.playOne(song) } }
            if (list.size > 250) item { EmptyNote("Showing the first 250 of ${list.size}. Type more to narrow it down.") }
        }
    }
}

@Composable fun MixScreen() {
    val nav = LocalNav.current
    var picked by remember { mutableStateOf(model.mixPicked) }
    Column {
        SheetTop("Mix", "Shuffle several trackers together", close = { nav.open = false })
        if (model.mixing.isNotEmpty()) {
            val names = model.mixing.map { key -> model.artists.find { it.key == key }?.name ?: key }
            Row(Modifier.padding(21.dp, 0.dp, 21.dp, 14.dp).fillMaxWidth().background(Color.White.copy(alpha = .06f), RoundedCornerShape(12.dp)).padding(13.dp, 11.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                Text(buildAnnotatedString { append("Mixing "); withStyle(SpanStyle(fontWeight = FontWeight.Bold)) { append(names.take(3).joinToString(", ") + if (names.size > 3) " +${names.size - 3} more" else "") } }, Modifier.weight(1f), style = type(13))
                SmallPill("Stop") { model.stopMix() }
            }
        }
        PickBar(picked.size, model.artists.size, Modifier.padding(21.dp, 0.dp, 21.dp, 6.dp), { picked = model.artists.map { it.key }.toSet() }, { picked = emptySet() })
        val ground = look.sheet
        LazyColumn(Modifier.weight(1f).drawWithContent { drawContent(); val from = size.height - 26.dp.toPx(); drawRect(Brush.verticalGradient(listOf(ground.copy(alpha = 0f), ground), from, size.height), androidx.compose.ui.geometry.Offset(0f, from)) }, contentPadding = PaddingValues(bottom = 20.dp)) {
            items(model.artists, { it.key }) { artist ->
                val on = artist.key in picked
                Row(Modifier.padding(horizontal = 21.dp).fillMaxWidth().press(role = Role.Checkbox) { picked = if (on) picked - artist.key else picked + artist.key }.semantics { toggleableState = androidx.compose.ui.state.ToggleableState(on) }.height(56.dp).line(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                    Checkbox(on, 21.dp)
                    Column { Text(artist.name, style = type(15, 600), maxLines = 1); Text(count(artist.sections.size, "section"), color = look.dim, style = type(12)) }
                }
            }
        }
        Column(Modifier.padding(21.dp, 0.dp, 21.dp, 14.dp), Arrangement.spacedBy(9.dp), Alignment.CenterHorizontally) {
            GoBtn(if (picked.size > 1) "Shuffle ${picked.size} trackers" else "Shuffle", picked.isNotEmpty()) { model.startMix(picked) }
            if (model.mixStatus.isNotEmpty()) Text(model.mixStatus, color = look.dim, style = type(12.5))
        }
    }
}

private val MEDALS = listOf(Color(0xFFFFD54A), Color(0xFFD6DDE6), Color(0xFFE0A36B))

@Composable fun BoardScreen() {
    val nav = LocalNav.current
    val official = model.artists.filter { !it.custom }
    var key by rememberSaveable { mutableStateOf(model.artist?.key) }
    val artist = official.find { it.key == key } ?: official.firstOrNull() ?: return EmptyNote("Loading…")
    var era by rememberSaveable(artist.key) { mutableStateOf<String?>(null) }
    var again by remember { mutableIntStateOf(0) }
    val board by produceState<Reply?>(null, artist.key, era, again, model.username) { value = null; value = model.site.send("/api/leaderboard?artist=${encode(artist.key)}" + (era?.let { "&era=${encode(it)}" } ?: "")) }
    fun rows(name: String) = (board?.json?.get(name) as? JsonArray).orEmpty().map { it.jsonObject }
    fun JsonObject.plays() = (this["n"] as? JsonPrimitive)?.intOrNull ?: 0
    @Composable fun Title(text: String) = Text(text, Modifier.semantics { heading() }, style = type(17, 700))
    @Composable fun Note(text: String) = Text(text, color = look.dim, style = type(12))
    @Composable fun Row(rank: Int, name: String, plays: Int) = Row(Modifier.fillMaxWidth().height(39.dp).line().padding(horizontal = 4.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        Text("$rank", Modifier.widthIn(min = 26.dp), MEDALS.getOrNull(rank - 1) ?: look.dim, style = type(15, 800), textAlign = TextAlign.Center)
        Text(name, Modifier.weight(1f), if (name == model.username) look.accent else look.text, style = type(15, 600), maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(count(plays, "play"), color = look.muted, style = type(13))
    }
    Column {
        SheetTop("Leaderboards", "Who has played each artist and era the most", close = { nav.open = false })
        Choice("Artist", official.map { it.key to it.name }, Modifier.padding(21.dp, 4.dp, 21.dp, 0.dp), { key = it }) {
            Row(Modifier.fillMaxWidth().height(46.dp).background(Color.White.copy(alpha = .06f), RoundedCornerShape(12.dp)).border(1.dp, Color.White.copy(alpha = .14f), RoundedCornerShape(12.dp)).padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically) { Text(artist.name, Modifier.weight(1f), style = type(16)); Pic(R.drawable.i_down, 14.dp) }
        }
        val reply = board
        if (reply == null) { Box(Modifier.fillMaxWidth().padding(48.dp), Alignment.Center) { CircularProgressIndicator() }; return@Column }
        if (!reply.ok) { EmptyNote("Couldn't load the leaderboard.", action = "Try again") { again += 1 }; return@Column }
        val top = rows("top")
        val eras = rows("eras")
        val me = reply.json["me"] as? JsonObject
        val mine = reply.json["myEras"] as? JsonObject
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(21.dp, 24.dp, 21.dp, 20.dp)) {
            item {
                Column(Modifier.padding(bottom = 14.dp), Arrangement.spacedBy(2.dp)) {
                    if (era != null) LinkBtn("‹ All ${artist.name} eras") { era = null }
                    Title(era ?: "Top ${artist.name} listeners")
                    Note("${count((reply.json["listeners"] as? JsonPrimitive)?.intOrNull ?: top.size, "listener")} · counts songs played 30+ seconds")
                }
                if (model.username == null) Box(Modifier.padding(bottom = 8.dp).fillMaxWidth().press { nav.sheet = Sheet.Account }.height(39.dp).background(look.surface, RoundedCornerShape(10.dp)), Alignment.Center) { Text("Log in to get on the leaderboards", color = look.accent, style = type(14, 600)) }
                if (top.isEmpty()) EmptyNote("Nobody is on this board yet.")
            }
            itemsIndexed(top) { i, row -> Row(i + 1, row.text("username"), row.plays()) }
            val rank = me?.text("rank")?.toIntOrNull() ?: 0
            if (me != null && rank > top.size) item { Row(rank, model.username ?: "", me.plays()) }
            if (era == null && eras.isNotEmpty()) {
                item { Column(Modifier.padding(top = 28.dp, bottom = 8.dp), Arrangement.spacedBy(2.dp)) { Title("Eras"); Note("Tap an era for its full board") } }
                items(eras) { row ->
                    val name = row.text("era")
                    Column(Modifier.padding(bottom = 6.dp).fillMaxWidth().press { era = name }.background(Color.White.copy(alpha = .05f), RoundedCornerShape(12.dp)).padding(12.dp, 11.dp), Arrangement.spacedBy(4.dp)) {
                        Text(name, style = type(14.5, 700), maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                            Text("👑 ${row.text("username")} · ${"%,d".format(row.plays())}", color = look.muted, style = type(12.5), maxLines = 1)
                            mine?.text(name)?.takeIf { it.isNotEmpty() }?.let { Text("You: $it", color = look.accent, style = type(12.5)) }
                        }
                    }
                }
            }
        }
    }
}

/** The covers of a playlist: four of them, or the first one when there are fewer. */
@Composable fun PlaylistArt(list: Playlist, size: Dp, corner: Dp, modifier: Modifier = Modifier) {
    val covers = list.songs.asSequence().map { it.era to model.coverFor(it.era, it) }.filter { it.second.isNotEmpty() }.distinctBy { it.second }.take(4).toList()
    Box(modifier.size(size).clip(RoundedCornerShape(corner)).background(Color(0xFF1D221E)), Alignment.Center) {
        if (covers.size == 4) Column { covers.chunked(2).forEach { pair -> Row { pair.forEach { (era, url) -> Cover(era, url, Modifier.size(size / 2), corner = 0.dp) } } } }
        else if (covers.isNotEmpty()) Cover(covers[0].first, covers[0].second, Modifier.size(size), corner = 0.dp)
        else Pic(R.drawable.i_note, size * .42f, look.dim)
    }
}

@Composable fun PlaylistRow(list: Playlist, modifier: Modifier = Modifier, end: @Composable () -> Unit = {}) = Row(modifier.fillMaxWidth().line().padding(vertical = 9.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
    PlaylistArt(list, 52.dp, 6.dp)
    Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) { Text(list.name, style = type(15.5, 500, -.2), maxLines = 1, overflow = TextOverflow.Ellipsis); Text(count(list.songs.size, "song"), color = look.muted, style = type(12.5)) }
    end()
}

/** The page of what was played lately, which has no playlist's id. */
private const val RECENT = "recently played"

@Composable fun LibraryScreen() {
    val nav = LocalNav.current
    val scroll = rememberLazyListState()
    if (nav.playlist == RECENT) return RecentScreen()
    if (nav.playlist == DOWNLOADS) return DownloadsScreen()
    model.playlists.find { it.id == nav.playlist }?.let { return if (nav.adding) AddSongs(it) else PlaylistScreen(it) }
    val lists = model.playlists
    LazyColumn(Modifier.fillMaxSize().testTag("library"), scroll, PaddingValues(21.dp, 0.dp, 21.dp, 20.dp)) {
        item {
            SheetTop("Library", if (lists.isEmpty()) "Saved on this device" else "${count(lists.size, "playlist")} · ${count(lists.sumOf { it.songs.size }, "song")}", side = 0.dp, close = { nav.open = false })
            Row(Modifier.fillMaxWidth().press { nav.playlist = RECENT }.height(50.dp).background(look.surface, RoundedCornerShape(14.dp)).padding(horizontal = 14.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) { Pic(R.drawable.i_recent, 21.dp, look.accent); Text("Recently played", Modifier.weight(1f), style = type(15.5, 500)); Pic(R.drawable.i_forward, 15.dp, look.dim) }
            Row(Modifier.fillMaxWidth().press { nav.playlist = DOWNLOADS }.testTag("open-downloads").padding(top = 8.dp).height(50.dp).background(look.surface, RoundedCornerShape(14.dp)).padding(horizontal = 14.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) { Pic(R.drawable.i_get_app, 21.dp, look.accent); Text("Downloads", Modifier.weight(1f), style = type(15.5, 500)); if (model.downloads.items.isNotEmpty()) Text(size(model.downloads.bytes), color = look.muted, style = type(14)); Pic(R.drawable.i_forward, 15.dp, look.dim) }
            Row(Modifier.padding(top = 18.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Text("Playlists", Modifier.weight(1f).semantics { heading() }, style = type(18, 700, -.4))
                Row(Modifier.press("New playlist") { nav.newPlaylist() }.testTag("new-playlist").height(32.dp).background(look.soft, CircleShape).padding(horizontal = 13.dp), Arrangement.spacedBy(5.dp), Alignment.CenterVertically) { Pic(R.drawable.i_plus, 14.dp, look.accent); Text("New", color = look.accent, style = type(13.5, 700)) }
            }
            if (lists.isEmpty()) EmptyNote("No playlists yet.\nMake one and add songs to it.")
        }
        items(lists, { it.id }) { list -> PlaylistRow(list, Modifier.press { nav.playlist = list.id }) }
        item { Box(Modifier.padding(top = 8.dp).fillMaxWidth(), Alignment.Center) { LinkBtn("Got a playlist code from a friend?", tint = look.dim) { nav.ask = Ask("Get a Shared Playlist", "Enter the code your friend sent you.", "Get", value = "", hint = "Six-character code") { code -> model.scope.launch { model.say(model.getShared(code)) } } } } }
    }
}

@Composable private fun RecentScreen() {
    val nav = LocalNav.current
    Column {
        SheetTop("Recently played", back = "Library" to { nav.playlist = null }, close = { nav.open = false }) {
            if (model.history.isNotEmpty()) LinkBtn("Clear") { val before = model.history; model.saveHistory(emptyList()); model.say("Recently played cleared", "Undo") { model.saveHistory(before) } }
        }
        if (model.history.isEmpty()) EmptyNote("No listening history yet.")
        else LazyColumn(Modifier.fillMaxSize().testTag("history"), contentPadding = PaddingValues(bottom = 24.dp)) { itemsIndexed(model.history, { i, song -> "$i${song.key}" }) { _, song -> SongRow(song, cover = true, showEra = true) { model.playOne(song) } } }
    }
}

@Composable private fun PlaylistScreen(list: Playlist) {
    val nav = LocalNav.current
    LazyColumn(Modifier.fillMaxSize().testTag("songs"), contentPadding = PaddingValues(bottom = 24.dp)) {
        item("top") {
            SheetTop(list.name, count(list.songs.size, "song"), "Library" to { nav.playlist = null }, close = { nav.open = false })
            Row(Modifier.padding(21.dp, 0.dp, 21.dp, 12.dp), Arrangement.spacedBy(18.dp), Alignment.CenterVertically) {
                PlaylistArt(list, 136.dp, 8.dp, Modifier.shadow(20.dp, RoundedCornerShape(8.dp)))
                Column(Modifier.weight(1f), Arrangement.spacedBy(14.dp)) {
                    PlayRow({ model.playFrom(list, null, false) }, { model.playFrom(list, null, true) }, list.songs.isNotEmpty())
                    Column {
                        Row(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                            LinkBtn("Add songs", tint = look.muted) { nav.adding = true }
                            LinkBtn("Share", tint = look.muted) { model.scope.launch { model.share(list)?.let { (code, text) -> nav.ask = Ask(code, text, "Done", cancel = false) {} } } }
                            LinkBtn("Rename", tint = look.muted) { nav.ask = Ask("Rename Playlist", button = "Save", value = list.name) { model.renamePlaylist(list.id, it) } }
                        }
                        Row(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                            LinkBtn("Download", tint = look.muted) { model.downloads.add(list.songs) }
                            LinkBtn("Delete", tint = tagColor("snippet")) { nav.ask = Ask("Delete Playlist?", "\"${list.name}\" will be removed from this device.", "Delete", danger = true) { nav.playlist = null; model.deletePlaylist(list) } }
                        }
                    }
                }
            }
            if (list.songs.isEmpty()) EmptyNote("No songs in here yet.")
        }
        itemsIndexed(list.songs, { i, song -> "$i${song.key}" }) { i, song -> SongRow(song, number = i + 1, showEra = true, playlist = list) { model.playFrom(list, song) } }
    }
}

@Composable private fun AddSongs(list: Playlist) {
    val nav = LocalNav.current
    var query by remember { mutableStateOf("") }
    val words = query.trim()
    val found = remember(words, model.visible) { if (words.isEmpty()) model.visible else model.visible.filter { it.name.contains(words, true) } }
    Column {
        SheetTop("Add Songs", list.name, list.name to { nav.adding = false }, close = { nav.open = false })
        Field(query, "Find songs to add", Modifier.padding(21.dp, 0.dp, 21.dp, 8.dp), icon = R.drawable.i_search, height = 42.dp) { query = it }
        if (found.isEmpty()) EmptyNote("No songs found.")
        else LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 24.dp)) {
            itemsIndexed(found.take(300), { i, song -> "$i${song.key}" }) { _, song ->
                val there = song in list.songs
                SongRow(song, cover = true, showEra = true, end = { RoundBtn(if (there) R.drawable.i_check else R.drawable.i_plus, if (there) "In this playlist" else "Add to playlist", tint = look.accent, ground = look.surfaceHigh, enabled = !there && model.rules.playable(song)) { model.addTo(list, song) } }) { model.playOne(song) }
            }
        }
    }
}
