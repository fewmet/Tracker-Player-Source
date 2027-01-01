package app.trackerplayer

import android.content.ClipData
import androidx.compose.foundation.background
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.shape.*
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.*
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import app.trackerplayer.core.*
import kotlinx.coroutines.launch

sealed interface Sheet {
    data object Artists : Sheet
    data object Account : Sheet
    data object LyricsLookSheet : Sheet
    class SongMenu(val song: Song, val playlist: Playlist?) : Sheet
    class SongInfo(val song: Song) : Sheet
    class AddTo(val song: Song) : Sheet
    class Tracker(val artist: Artist?) : Sheet
    class Report(val song: Song?) : Sheet
    data object Sound : Sheet
}

@OptIn(ExperimentalMaterial3Api::class, androidx.compose.ui.ExperimentalComposeUiApi::class)
@Composable fun Sheets() {
    val nav = LocalNav.current
    val sheet = nav.sheet ?: return
    ModalBottomSheet({ nav.sheet = null }, sheetState = rememberModalBottomSheetState(true), containerColor = look.sheet, contentColor = look.text, shape = RoundedCornerShape(topStart = 20.dp, topEnd = 20.dp), dragHandle = { Grabber() }) {
        Box(Modifier.semantics { testTagsAsResourceId = true }.navigationBarsPadding().imePadding()) {
            when (sheet) {
                Sheet.Artists -> ArtistsSheet()
                Sheet.Account -> AccountSheet()
                Sheet.LyricsLookSheet -> Body("Lyrics look") { LyricsLookSettings() }
                is Sheet.SongMenu -> SongMenu(sheet)
                is Sheet.SongInfo -> SongInfo(sheet.song)
                is Sheet.AddTo -> AddToSheet(sheet.song)
                is Sheet.Tracker -> TrackerSheet(sheet.artist)
                is Sheet.Report -> ReportSheet(sheet.song)
                Sheet.Sound -> Body("Sound") { SoundScreen() }
            }
        }
    }
}

@Composable private fun Body(title: String, sub: String = "", content: @Composable ColumnScope.() -> Unit) {
    val nav = LocalNav.current
    Column(Modifier.fillMaxWidth()) {
        SheetTop(title, sub, close = { nav.sheet = null })
        Column(Modifier.verticalScroll(rememberScrollState()).padding(21.dp, 6.dp, 21.dp, 24.dp), Arrangement.spacedBy(14.dp), content = content)
    }
}

/** What can be done with a song, behind its three dots. */
@Composable fun SongMenu(menu: Sheet.SongMenu) {
    val nav = LocalNav.current
    val context = LocalContext.current
    val clipboard = LocalClipboard.current
    val song = menu.song
    val playable = model.rules.playable(song)
    fun run(what: () -> Unit) { nav.sheet = null; what() }
    @Composable fun Line(icon: Int, label: String, tint: Color? = null, onClick: () -> Unit) = Row(Modifier.fillMaxWidth().press(onClick = onClick).height(50.dp).padding(horizontal = 5.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) { Pic(icon, 20.dp, tint ?: look.muted, slot = when (icon) { R.drawable.i_eras -> "actEra"; R.drawable.i_lyrics -> "actLyrics"; else -> slotOf(icon) }); Text(label, color = tint ?: look.text, style = type(15.5, 500), maxLines = 1, overflow = TextOverflow.Ellipsis) }
    Column(Modifier.padding(horizontal = 21.dp)) {
        Row(Modifier.fillMaxWidth().line(.1f).padding(bottom = 12.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            Cover(song.era, model.coverFor(song.era, song), Modifier.size(52.dp), corner = 6.dp)
            Column(Modifier.weight(1f), Arrangement.spacedBy(4.dp)) { Text(songHeading(song, model.titles), style = type(15, 600, -.2), maxLines = 1, overflow = TextOverflow.Ellipsis); SongFacts(song, true) }
        }
        Column(Modifier.verticalScroll(rememberScrollState()).padding(vertical = 6.dp)) {
            Line(R.drawable.i_info, "Song info") { nav.sheet = Sheet.SongInfo(song) }
            if (playable && song != model.current) {
                Line(R.drawable.i_play_next, "Play next") { run { model.playNext(song) } }
                Line(R.drawable.i_to_queue, "Add to queue") { run { model.addToQueue(song) } }
            }
            Line(R.drawable.i_add_to_playlist, "Add to playlist") { nav.sheet = Sheet.AddTo(song) }
            if (model.downloads.has(song) || model.downloads.isWaiting(song)) Line(R.drawable.i_delete, "Remove download") { run { model.downloads.remove(song); model.say("Download removed") } }
            else if (playable && Downloads.can(song)) Line(R.drawable.i_get_app, "Download for offline") { run { model.downloads.add(listOf(song)) } }
            if (playable && Downloads.can(song)) Line(R.drawable.i_edit, if (model.edits.of(song) != null) "Change your edit" else "Edit song") { run { nav.editing = song } }
            menu.playlist?.let { list -> Line(R.drawable.i_delete, "Remove from ${list.name}", tagColor("snippet")) { run { model.removeFrom(list, song) } } }
            Line(R.drawable.i_eras, "Go to ${song.era}") { model.goToEra(song, nav) }
            Line(R.drawable.i_link, "Copy song link") { run { model.scope.launch { clipboard.setClipEntry(ClipEntry(ClipData.newPlainText("Song link", model.songLink(song)))); model.say("Song link copied") } } }
            if (song.trackerCellLink.startsWith("https://")) Line(R.drawable.i_tracker, "Open in tracker") { run { context.openWeb(song.trackerCellLink) } }
            if (song == model.current) Line(R.drawable.i_lyrics, "Lyrics") { run { nav.lyrics = true } }
            if (song == model.current) Line(R.drawable.i_sound, "Sound") { nav.sheet = Sheet.Sound }
            if (song == model.current && model.lastFm.key.isNotEmpty() && !model.lastFm.auto && !model.lastFm.sent) Line(R.drawable.i_scrobble, "Scrobble to Last.fm") { run { model.lastFm.scrobble() } }
            if (playable && song.link.startsWith("/")) Line(R.drawable.i_save, "Download (tagged)") { run { model.say("Saving…"); model.scope.launch { model.say(saveSong(context.applicationContext, song)) } } }
            if (song.originalLink.startsWith("http")) Line(R.drawable.i_open_out, "Direct download link") { run { context.openWeb(song.originalLink) } }
            Line(R.drawable.i_notice, "Report a problem") { nav.sheet = Sheet.Report(song) }
        }
    }
}

@Composable private fun SongInfo(song: Song) = Body("Song info") {
    val context = LocalContext.current
    val (title, credits) = listTitle(song, model.titles)
    val facts = listOf("Era" to song.era, "Type" to song.type, "Quality" to song.quality, "Available" to song.availableLength, "Length" to song.length, "Date" to song.date, "Section" to song.section).filter { it.second.isNotBlank() }
    val links = listOf("Open in tracker" to song.trackerCellLink.takeIf { it.startsWith("https://") }, "Direct download link" to song.originalLink.takeIf { it.startsWith("http") }).filter { it.second != null }
    Row(Modifier.padding(bottom = 4.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
        Cover(song.era, model.coverFor(song.era, song), Modifier.size(112.dp))
        Column(Modifier.weight(1f), Arrangement.spacedBy(5.dp)) { Text(title, style = type(20, 700, -.3)); Text(listOf(credits, "${model.artistOf(song)} · ${song.era}").filter { it.isNotEmpty() }.joinToString("\n"), color = look.muted, style = type(14, line = 20)) }
    }
    if (song.notes.isNotBlank()) SetGroup("Notes") { row { SelectionContainer { Text(song.notes, Modifier.padding(vertical = 12.dp).fillMaxWidth(), style = type(15, line = 21.75)) } } }
    SetGroup("Details") { facts.forEach { (label, value) -> row { Row(Modifier.padding(vertical = 12.dp), Arrangement.spacedBy(16.dp)) { Text(label, style = type(15)); Text(value, Modifier.weight(1f), look.muted, style = type(15), textAlign = TextAlign.End) } } } }
    if (links.isNotEmpty()) SetGroup("Links") { links.forEach { (label, address) -> row { Box(Modifier.fillMaxWidth().press { context.openWeb(address!!) }.height(48.dp), Alignment.CenterStart) { Text(label, color = look.accent, style = type(15)) } } } }
}

@Composable private fun AddToSheet(song: Song) {
    val nav = LocalNav.current
    val (title, credits) = listTitle(song, model.titles)
    Body("Add to playlist") {
        Text(listOf(title, credits).filter { it.isNotEmpty() }.joinToString("\n"), color = look.muted, style = type(13, 600))
        Column {
            Row(Modifier.fillMaxWidth().press { nav.newPlaylist(song) }.padding(vertical = 9.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) { Box(Modifier.size(52.dp).background(look.surfaceHigh, RoundedCornerShape(6.dp)), Alignment.Center) { Pic(R.drawable.i_plus, 22.dp, look.accent) }; Text("New playlist", style = type(15.5, 500)) }
            if (model.playlists.isEmpty()) EmptyNote("No playlists yet.")
            model.playlists.forEach { list -> PlaylistRow(list, Modifier.press { nav.sheet = null; model.addTo(list, song) }) { if (song in list.songs) Pic(R.drawable.i_check, 20.dp, look.accent) } }
        }
    }
}

@Composable private fun ArtistsSheet() {
    val nav = LocalNav.current
    val list = rememberLazyListState()
    var edit by remember { mutableStateOf(false) }
    var query by remember { mutableStateOf("") }
    val shown = if (edit || query.isBlank()) model.artists else model.artists.filter { it.name.contains(query.trim(), true) }
    Column(Modifier.fillMaxHeight()) {
        SheetTop("Trackers", close = { nav.sheet = null }) { LinkBtn(if (edit) "Done" else "Edit") { edit = !edit } }
        if (edit) Row(Modifier.padding(21.dp, 4.dp), Arrangement.spacedBy(16.dp)) {
            LinkBtn("+ Add your own tracker") { nav.sheet = Sheet.Tracker(null) }
            if (model.hiddenCount > 0) LinkBtn("Show removed") { model.showRemoved() }
            LinkBtn("Reset order") { model.resetOrder() }
        } else Field(query, "Find an artist", Modifier.padding(21.dp, 0.dp, 21.dp, 8.dp), icon = R.drawable.i_search, height = 42.dp) { query = it }
        LazyColumn(Modifier.weight(1f).testTag("artists"), list) {
            items(shown, { it.key }) { artist ->
                val offset = remember { mutableFloatStateOf(0f) }
                val on = artist.key == model.artist?.key
                Row(Modifier.dragged(offset).background(look.sheet).padding(horizontal = 21.dp).fillMaxWidth().then(if (edit) Modifier else Modifier.press { nav.sheet = null; nav.era = null; if (!on) model.open(artist) }).heightIn(min = 66.dp).line().padding(vertical = 8.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                    Cover(artist.name, model.photos[artist.key] ?: "", Modifier.size(38.dp), corner = 19.dp)
                    Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
                        Text(artist.name, style = type(15.5, 500, -.2), maxLines = 1, overflow = TextOverflow.Ellipsis)
                        if (artist.credits.isNotEmpty()) Text("Maintained by: ${artist.credits}", color = look.muted, style = type(14.0), maxLines = 2, overflow = TextOverflow.Ellipsis)
                        Text(count(artist.sections.size, "section") + if (model.firstTracker == artist.key) " · opens by default" else "", color = look.muted, style = type(12.5), maxLines = 1)
                    }
                    if (edit) {
                        if (artist.custom) RoundBtn(R.drawable.i_edit, "Edit ${artist.name}", tint = look.muted) { nav.sheet = Sheet.Tracker(artist) }
                        RoundBtn(R.drawable.i_remove, "Remove ${artist.name}", drawing = 15.dp, tint = look.muted) { model.removeArtist(artist) }
                        DragHandle(list, artist.key, artist.name, offset) { by -> model.artists.indexOfFirst { it.key == artist.key }.let { model.moveArtist(it, it + by) } }
                    } else if (on) Pic(R.drawable.i_check, 20.dp, look.accent, "Open now")
                }
            }
            if (shown.isEmpty()) item { EmptyNote("No artists found.") }
        }
    }
}

@Composable private fun TrackerSheet(artist: Artist?) {
    val nav = LocalNav.current
    val scope = rememberCoroutineScope()
    var name by remember { mutableStateOf(artist?.name ?: "") }
    fun address(gid: String) = "https://docs.google.com/spreadsheets/d/${artist?.sheetId}/edit#gid=$gid"
    var link by remember { mutableStateOf(artist?.let { address(it.sections[0].gid) } ?: "") }
    val tabs = remember { mutableStateListOf<Pair<String, String>>().apply { artist?.sections?.forEach { add(it.name to address(it.gid)) }; if (isEmpty()) add("Unreleased" to "") } }
    var wrong by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    @Composable fun label(text: String) = Text(text, color = look.muted, style = type(13, 600))
    Body(if (artist == null) "Add a Tracker" else "Edit Tracker", "Only you see trackers you add") {
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) { label("Name"); Field(name, "e.g. Lil Tecca", last = false, boxed = true) { name = it.take(60) } }
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) { label("Google Sheet link"); Field(link, "https://docs.google.com/spreadsheets/d/...", last = false, boxed = true) { link = it } }
            Text(buildAnnotatedString {
                append("Open the tracker in Google Sheets and copy the address. For each tab you want (Unreleased, Released...), click that tab and copy the address again - it ends in ")
                withStyle(SpanStyle(look.muted, fontWeight = FontWeight.Bold)) { append("gid=") }
                append(" and a number.")
            }, color = look.dim, style = type(12.5, line = 18))
            tabs.forEachIndexed { i, (tab, address) ->
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                    Field(tab, "Tab name", Modifier.width(122.dp), last = false, boxed = true) { tabs[i] = it.take(60) to address }
                    Field(address, "Link to that tab (ends in gid=...)", Modifier.weight(1f), boxed = true) { tabs[i] = tab to it }
                    RoundBtn(R.drawable.i_close, "Remove tab", size = 30.dp, drawing = 11.dp, tint = Red, ground = Color.White.copy(alpha = .08f)) { if (tabs.size > 1) tabs.removeAt(i) }
                }
            }
            LinkBtn("+ Add another tab", Modifier.align(Alignment.CenterHorizontally)) { tabs += (if (tabs.size == 1) "Released" else "") to "" }
            Text(wrong ?: "", color = Red, style = type(13), minLines = 1)
            MainButton(if (busy) "Checking the sheet..." else "Save tracker", Modifier.fillMaxWidth(), enabled = !busy) {
                busy = true
                scope.launch { wrong = model.addTracker(name, link, tabs.toList(), artist?.key); busy = false; if (wrong == null) { nav.sheet = null; nav.era = null; nav.tab = Tab.ERAS; model.say("${name.trim()} added") } }
            }
        }
    }
}
/** The site's red for things that went wrong or can't be undone. */
private val Red = Color(0xFFFF6B6B)

/** What was typed stays until it is sent, also when the sheet is pulled away by accident. */
private var reportText by mutableStateOf("")
private var reportContact by mutableStateOf("")

@Composable private fun ReportSheet(song: Song?) = Body("Report a problem") {
    val nav = LocalNav.current
    var withSong by remember { mutableStateOf(true) }
    var wrong by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    Field(reportText, "What went wrong?", Modifier.testTag("report-text"), boxed = true, tall = true) { reportText = it.take(1500) }
    Field(reportContact, "Discord name, if you want an answer", boxed = true) { reportContact = it.take(80) }
    if (song != null) Row(Modifier.fillMaxWidth().toggleable(withSong, remember { MutableInteractionSource() }, null, role = Role.Checkbox) { withSong = it }.heightIn(min = 44.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        Checkbox(withSong, 22.dp)
        Text(buildAnnotatedString { append("Include the song: "); withStyle(SpanStyle(look.text, fontWeight = FontWeight.Bold)) { append(songHeading(song, model.titles)) } }, color = look.muted, style = type(14, line = 20))
    }
    Text("Also sends ${if (model.username == null) "" else "your username, "}the app's version and your phone's model.", color = look.muted, style = type(14, line = 20))
    if (wrong.isNotEmpty()) Text(wrong, color = Red, style = type(14))
    MainButton(if (busy) "Sending..." else "Send report", Modifier.fillMaxWidth().testTag("report-send"), enabled = !busy) {
        busy = true; wrong = ""
        // the sheet can be closed while it is on its way
        model.scope.launch {
            val problem = model.report(reportText, reportContact, song.takeIf { withSong })
            busy = false
            if (problem != null) wrong = problem else { reportText = ""; if (nav.sheet is Sheet.Report) nav.sheet = null; model.say("Report sent. Thanks") }
        }
    }
}

@Composable private fun AccountSheet() {
    val nav = LocalNav.current
    val scope = rememberCoroutineScope()
    var mode by remember { mutableStateOf("login") }
    var name by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var next by remember { mutableStateOf("") }
    var again by remember { mutableStateOf("") }
    var wrong by remember { mutableStateOf("") }
    var note by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    val who = model.username
    fun go(to: String) { mode = to; wrong = ""; note = ""; password = ""; next = ""; again = "" }
    fun run(work: suspend () -> String?, done: () -> Unit) {
        busy = true; wrong = ""
        scope.launch { val problem = work(); busy = false; if (problem != null) wrong = problem else { go("login"); done() } }
    }
    @Composable fun words(text: AnnotatedString) = Text(text, Modifier.padding(vertical = 4.dp), look.muted, style = type(14, line = 20))
    @Composable fun words(text: String) = words(AnnotatedString(text))
    @Composable fun problem() = Text(wrong, color = Red, style = type(13), minLines = 1)
    @Composable fun second(text: String, danger: Boolean = false, tag: String = "", onClick: () -> Unit) =
        Box(Modifier.fillMaxWidth().press { if (!busy) onClick() }.testTag(tag).height(46.dp).background(if (danger) Color(0x24FF5A5A) else Color.White.copy(alpha = .08f), RoundedCornerShape(12.dp)), Alignment.Center) { Text(text, color = if (danger) Red else look.text, style = type(15, 700)) }
    Body("Account") {
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            if (who == null) {
                val new = mode == "new"
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    listOf("login" to "Log in", "new" to "Create account").forEach { (to, text) ->
                        val on = (to == "new") == new
                        Box(Modifier.weight(1f).press(role = Role.Tab) { go(to) }.semantics { selected = on }.height(37.dp).background(if (on) look.accent else Color.White.copy(alpha = .06f), RoundedCornerShape(10.dp)), Alignment.Center) { Text(text, color = if (on) look.ink else look.text, style = type(14, 600)) }
                    }
                }
                words(if (new) "Pick a username - it shows on the leaderboards. No email needed." else "Log in to get your playlists, settings, design and edited songs on this device.")
                Field(name, "Username", Modifier.testTag("username"), last = false, boxed = true) { name = it.take(20) }
                Field(password, if (new) "Password (8+ characters)" else "Password", Modifier.testTag("password"), secret = true, last = !new, boxed = true) { password = it.take(200) }
                if (new) Field(again, "Type the password again", secret = true, boxed = true) { again = it.take(200) }
                problem()
                MainButton(if (busy) (if (new) "Creating..." else "Logging in...") else if (new) "Create account" else "Log in", Modifier.fillMaxWidth().testTag("enter"), enabled = !busy) {
                    if (new && password != again) wrong = "The passwords don't match."
                    else if (name.isBlank() || password.isEmpty()) wrong = "Type your username and password."
                    else run({ model.enter(name, password, new) }) { nav.sheet = null; if (model.toast == null) model.say(if (new) "Account created - welcome, ${model.username}" else "Logged in as ${model.username}") }
                }
                if (new) Text("Forgot passwords can't be reset by email, so keep it somewhere safe.", color = look.dim, style = type(12))
            } else if (mode == "password") {
                words("Changing your password logs you out everywhere else.")
                Field(password, "Current password", secret = true, last = false, boxed = true) { password = it.take(200) }
                Field(next, "New password (8+ characters)", secret = true, last = false, boxed = true) { next = it.take(200) }
                Field(again, "New password again", secret = true, boxed = true) { again = it.take(200) }
                problem()
                MainButton("Change password", Modifier.fillMaxWidth(), enabled = !busy) { if (next != again) wrong = "The new passwords don't match." else run({ model.changePassword(password, next) }) { note = "Password changed." } }
                second("Back") { go("login") }
            } else if (mode == "delete") {
                words("This deletes your account, synced playlists, your saved design, synced edited songs and leaderboard spots for good. Playlists, edited songs and the design already on this device stay here.")
                Field(password, "Password", secret = true, boxed = true) { password = it.take(200) }
                problem()
                second("Delete my account", danger = true) { run({ model.deleteAccount(password) }) { model.say("Account deleted") } }
                second("Back") { go("login") }
            } else {
                words(buildAnnotatedString { append("Logged in as "); withStyle(SpanStyle(look.text, fontWeight = FontWeight.Bold)) { append(who) }; append(". Your playlists, settings, design and edited songs follow you to any device you log in on.") })
                if (note.isNotEmpty()) Text(note, color = look.accent, style = type(13))
                second("Change password") { go("password") }
                second("Log out", tag = "logout") { run({ model.logOut(); null }) { model.say("Logged out - your playlists stay on this device") } }
                second("Delete account", danger = true) { go("delete") }
            }
        }
    }
}

// ================================================================ settings

class Rows { val all = mutableListOf<@Composable () -> Unit>(); fun row(what: @Composable () -> Unit) { all += what } }
/** A heading with a card of rows, and a thin line between the rows. */
@Composable fun SetGroup(title: String, rows: Rows.() -> Unit) = Column(verticalArrangement = Arrangement.spacedBy(7.dp)) {
    Capitals(title, Modifier.padding(start = 4.dp))
    Column(Modifier.fillMaxWidth().background(look.surface, RoundedCornerShape(14.dp)).padding(horizontal = 14.dp)) {
        Rows().apply(rows).all.forEachIndexed { i, row -> if (i > 0) Box(Modifier.fillMaxWidth().height(1.dp).background(look.hair)); row() }
    }
}
@Composable fun RowText(label: String, note: String?, modifier: Modifier) = Column(modifier, Arrangement.spacedBy(2.dp)) { Text(label, style = type(15, 500)); if (note != null) Text(note, color = look.dim, style = type(12)) }
fun Rows.switched(label: String, note: String?, on: Boolean, change: (Boolean) -> Unit) = row {
    Row(Modifier.fillMaxWidth().toggleable(on, remember { MutableInteractionSource() }, null, role = Role.Switch, onValueChange = change).heightIn(min = if (note == null) 52.dp else 60.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
        RowText(label, note, Modifier.weight(1f))
        val at by animateDpAsState(if (on) 20.dp else 2.dp, tween(180), label = "switch")
        Box(Modifier.size(44.dp, 26.dp).background(if (on) look.accent else Color.White.copy(alpha = .18f), CircleShape)) { Box(Modifier.offset(at, 2.dp).size(22.dp).shadow(2.dp, CircleShape).background(Color.White, CircleShape)) }
    }
}
fun Rows.goes(label: String, note: String? = null, tag: String = "", onClick: () -> Unit) = row { Row(Modifier.fillMaxWidth().press(onClick = onClick).testTag(tag).heightIn(min = if (note == null) 51.dp else 60.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) { RowText(label, note, Modifier.weight(1f)); Pic(R.drawable.i_forward, 15.dp, look.dim) } }
fun Rows.picks(label: String, value: String, choices: List<Pair<String, String>>, pick: (String) -> Unit) = row {
    Row(Modifier.fillMaxWidth().heightIn(min = 52.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
        RowText(label, null, Modifier.weight(1f))
        Choice(label, choices, pick = pick) { Row(Modifier.padding(vertical = 12.dp), Arrangement.spacedBy(5.dp), Alignment.CenterVertically) { Text(choices.find { it.first == value }?.second ?: "", color = look.accent, style = type(15, 600), maxLines = 1); Pic(R.drawable.i_down, 12.dp, look.dim) } }
    }
}

@Composable private fun LyricsLookSettings() {
    val style = model.lyricsLook
    SetGroup("Lyrics") {
        switched("Big cover", "Large cover art and title beside the lyrics", style.cover) { model.changeLyricsLook(style.copy(cover = it)) }
        picks("Text size", style.size, listOf("small" to "Small", "medium" to "Medium", "large" to "Large")) { model.changeLyricsLook(style.copy(size = it)) }
        switched("Shimmer", "White light that moves across the words", style.shimmer) { model.changeLyricsLook(style.copy(shimmer = it)) }
        switched("Falling sparks", "Small dots that fall from the words", style.sparks) { model.changeLyricsLook(style.copy(sparks = it)) }
    }
}

@Composable fun SettingsScreen() {
    val nav = LocalNav.current
    val context = LocalContext.current
    val clipboard = LocalClipboard.current
    LaunchedEffect(Unit) { model.askAboutDonations() }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).testTag("settings").padding(21.dp, 0.dp, 21.dp, 24.dp), Arrangement.spacedBy(20.dp)) {
        Box(Modifier.height(38.dp)) { SheetTop("Settings", side = 0.dp, close = { nav.settings = false }) }
        SetGroup("Account") {
            row { Row(Modifier.heightIn(min = 54.dp), verticalAlignment = Alignment.CenterVertically) { RowText(model.username ?: "Account", null, Modifier.weight(1f)); SmallPill(if (model.username == null) "Log in" else "Manage", Modifier.testTag("account")) { nav.sheet = Sheet.Account } } }
            goes("Wrapped", "Your year in eras and artists", "open-wrapped") { nav.openWrapped() }
            switched("Separate playlists per tracker", null, model.separate) { model.setFlag("trackerSeparateData", it) }
        }
        SetGroup("Look") { goes("Customize", "Themes, colors, song titles and your own buttons", "customize") { nav.customize = "main" } }
        SetGroup("Listening") {
            goes("Sound", "Equalizer, mastering and one loudness for all songs", "sound") { nav.sheet = Sheet.Sound }
            val down = model.downloads
            goes("Downloads and storage", if (down.items.isEmpty()) "Songs to play without a connection" else "${count(down.items.size, "song")}, ${size(down.bytes)}", "downloads-row") { nav.showDownloads() }
        }
        SetGroup("What shows up") {
            switched("Hide snippets", "Short clips never play or appear", model.rules.hideSnippets) { model.setFlag("trackerHideSnippets", it) }
            switched("Hide partial", "Songs with parts missing", model.rules.hidePartial) { model.setFlag("trackerHidePartial", it) }
            switched("Hide released songs", "Leaves out older versions of songs that are on streaming", model.rules.hideReleased) { model.setFlag("trackerHideReleased", it) }
            switched("Show unavailable", "List songs that have no file, greyed out", model.rules.showUnavailable) { model.setFlag("trackerShowUnavailable", it) }
            switched("Emoji in titles", null, !model.titles.hideEmoji) { model.setFlag("trackerHideEmoji", !it) }
        }
        LyricsLookSettings()
        SetGroup("Tracker") {
            picks("Open on start", model.firstTracker, model.artists.map { it.key to it.name }) { model.startWith(it) }
            goes("Copy link to this tracker") { model.scope.launch { clipboard.setClipEntry(ClipEntry(ClipData.newPlainText("Tracker link", model.trackerLink))); model.say("Tracker link copied") } }
            goes("Reload tracker") { nav.settings = false; model.load() }
            model.artist?.credits?.takeIf { it.isNotEmpty() }?.let { credits -> row { Column(Modifier.padding(vertical = 13.dp), Arrangement.spacedBy(3.dp)) { Text("Maintained by:", color = look.dim, style = type(12)); Text(credits, style = type(14)) } } }
        }
        SetGroup("Last.fm") {
            val on = model.lastFm.key.isNotEmpty()
            row { Row(Modifier.heightIn(min = 54.dp), verticalAlignment = Alignment.CenterVertically) { RowText("Last.fm", null, Modifier.weight(1f)); SmallPill(if (on) "Connected" else "Connect", Modifier.testTag("lastfm"), on) {
                if (on) nav.ask = Ask("Disconnect Last.fm?", "Songs will stop scrobbling from this device. You can connect again any time.", "Disconnect", danger = true) { model.lastFm.disconnect() } else model.lastFm.connect()
            } } }
            switched("Scrobble automatically", "Off: use Scrobble in the song's ⋯ menu", model.lastFm.auto) { model.lastFm.changeAuto(it) }
        }
        SetGroup("Help") { goes("Report a problem", "Wrong lyrics, songs that won't play", "report") { nav.sheet = Sheet.Report(model.current) } }
        model.donate?.let { address ->
            Row(Modifier.fillMaxWidth().press { nav.ask = Ask("Help keep the site up", model.donateText, "Donate", R.drawable.i_heart, pink = true, no = "Not now") { context.openWeb(address) } }.background(Pink.copy(alpha = .09f), RoundedCornerShape(14.dp)).padding(14.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                Pic(R.drawable.i_heart, 22.dp, Pink)
                Column(verticalArrangement = Arrangement.spacedBy(2.dp)) { Text("Help keep the site up", style = type(15, 700)); Text("Free, no ads. Hosting is paid out of pocket.", color = look.muted, style = type(12)) }
            }
        }
        Text("Tracker Player ${BuildConfig.VERSION_NAME}", Modifier.padding(start = 4.dp), look.dim, style = type(12))
    }
}
