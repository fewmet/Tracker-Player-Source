package app.trackerplayer

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.ReportDrawnWhen
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.animation.*
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.*
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.selected
import androidx.compose.foundation.border
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.trackerplayer.core.*
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.serialization.json.*

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        val dark = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT)
        enableEdgeToEdge(dark, dark)
        super.onCreate(savedInstanceState)
        model.lastFm.answered(intent)
        setContent {
            ReportDrawnWhen { model.eras.isNotEmpty() || model.problem != null }
            Look(paletteNow()) { App() }
        }
    }
    override fun onNewIntent(intent: Intent) { super.onNewIntent(intent); model.lastFm.answered(intent) }
    override fun onStart() { super.onStart(); model.comeBack() }
    override fun onStop() { super.onStop(); design.save(); model.edits.wentAway() }
}

enum class Tab(val label: String, val icon: Int) { ERAS("Eras", R.drawable.i_eras), SEARCH("Search", R.drawable.i_search), MIX("Mix", R.drawable.i_shuffle), BOARD("Leaderboard", R.drawable.i_trophy), LIBRARY("Library", R.drawable.i_library) }

/** Where the listener is. The player is the home page; everything else is a sheet over it, and Back takes the top one away. */
class Nav {
    var tab by mutableStateOf(Tab.ERAS)
    var open by mutableStateOf(false)
    var era by mutableStateOf<String?>(null)
    var playlist by mutableStateOf<String?>(null)
    var adding by mutableStateOf(false)
    var lyrics by mutableStateOf(false)
    var queue by mutableStateOf(false)
    private var settingsOpen by mutableStateOf(false)
    var settings: Boolean
        get() = settingsOpen
        set(on) { if (on) customize = null; settingsOpen = on }
    /** The page of Customize that lies over the settings. */
    var customize by mutableStateOf<String?>(null)
    var sheet by mutableStateOf<Sheet?>(null)
    /** The small window in the middle of the page. */
    var ask by mutableStateOf<Ask?>(null)

    val covered get() = open || lyrics || queue || settings
    fun home() { open = false; lyrics = false; queue = false; settings = false }
    fun showEra(name: String) { home(); sheet = null; era = name; tab = Tab.ERAS; open = true }
    fun showDownloads() { home(); sheet = null; playlist = DOWNLOADS; adding = false; tab = Tab.LIBRARY; open = true }
    fun pick(next: Tab) {
        val again = open && tab == next && !lyrics && !queue && !settings
        home(); open = true
        if (again) { if (next == Tab.ERAS) era = null; if (next == Tab.LIBRARY) playlist = null }
        tab = next
    }
    /** The song that is open in the editor. */
    var editing by mutableStateOf<app.trackerplayer.core.Song?>(null)
    val canGoBack get() = wrapped != null || ask != null || covered
    fun back() = when {
        wrapped != null -> wrapped = null
        ask != null -> if (ask!!.cancel) ask = null else Unit
        settings && customize != null -> customize = if (customize == "main") null else "main"
        settings -> settings = false
        queue -> queue = false
        lyrics -> lyrics = false
        tab == Tab.ERAS && era != null -> era = null
        tab == Tab.LIBRARY && adding -> adding = false
        tab == Tab.LIBRARY && playlist != null -> playlist = null
        else -> open = false
    }

    /** The year that Wrapped is showing, as the site sent it. */
    var wrapped by mutableStateOf<String?>(null)
    private var fetching = false
    fun openWrapped() {
        if (model.username == null) { sheet = Sheet.Account; model.say("Log in to see your Wrapped"); return }
        if (fetching) return
        fetching = true
        model.scope.launch {
            val reply = model.site.send("/api/me/wrapped?zone=" + encode(java.util.TimeZone.getDefault().id))
            fetching = false
            if (reply.ok) { sheet = null; wrapped = reply.text } else model.say(reply.error)
        }
    }
    private var toldWrapped = false
    /** Says once a year that Wrapped is there. The site knows who was told already, on any device. */
    suspend fun wrappedNotice() {
        if (model.username == null || toldWrapped) return
        val reply = model.site.send("/api/me/wrapped/status")
        if (!reply.ok || reply.json.text("show") != "true") return
        snapshotFlow { ask == null && sheet == null && wrapped == null }.first { it }
        toldWrapped = true
        ask = Ask("Your ${reply.json.text("year")} Wrapped is here", "Your top eras and artists, and where you rank. You can always find it in Settings.", "See it", no = "Not now") { openWrapped() }
        model.scope.launch { model.site.send("/api/me/wrapped/seen", buildJsonObject { put("year", reply.json.text("year").toInt()) }) }
    }

    private var toldReleased = false
    /** The two notices of the site, one after the other. */
    fun showNotices() {
        model.countStart()
        if (model.wants(Notice.START)) ask = Ask("Heads up", "Released songs on all platforms or SoundCloud/YouTube etc. are not available unless the OG file or OG version is available.", "Continue", R.drawable.i_notice, tick = true, cancel = false) { model.seen(Notice.START, it == "yes"); releasedNotice() }
        else releasedNotice()
    }
    fun releasedNotice() {
        if (ask != null || toldReleased || !model.wants(Notice.RELEASED)) return
        toldReleased = true
        ask = Ask("About the Released tab", "Released songs won't always play. Plenty of them are only listed on Spotify, Apple Music or SoundCloud, and those can't be played here — only songs with a direct file behind them will. Ones that can't be played are hidden unless you turn on \"Show unavailable\" in Settings.", "Continue", R.drawable.i_notice, tick = true, cancel = false) { model.seen(Notice.RELEASED, it == "yes") }
    }
    fun newPlaylist(song: Song? = null) {
        sheet = null
        ask = Ask("New Playlist", if (model.username == null) "Playlists are saved in this app. Deleting the app will delete them. Log in (Settings › Account) to keep them safe and have them on every device." else "", "Create", value = "") { name ->
            val id = model.makePlaylist(name, listOfNotNull(song))
            if (song != null) model.say("Added to $name") else playlist = id
        }
    }
}
val LocalNav = staticCompositionLocalOf<Nav> { error("no nav") }

fun android.content.Context.openWeb(address: String) {
    runCatching { startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(address)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }.onFailure { model.say("Nothing on this phone can open that link.") }
}

/** The site's phone page: the player, sheets over it, a small player on those sheets, and the tabs. */
@OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)
@Composable private fun App() {
    val nav = remember { Nav() }
    val tabs = rememberSaveableStateHolder()
    CompositionLocalProvider(LocalNav provides nav) {
        LaunchedEffect(Unit) { nav.showNotices() }
        LaunchedEffect(model.artist?.key) { nav.releasedNotice() }
        LaunchedEffect(model.username) { nav.wrappedNotice() }
        BackHandler(nav.canGoBack) { nav.back() }
        val small = nav.covered && model.current != null
        val room = if (small) 68.dp else 0.dp
        Box(Modifier.fillMaxSize().semantics { testTagsAsResourceId = true }) {
            Ambient(model.current?.let { model.coverFor(it.era, it) } ?: "")
            Column(Modifier.fillMaxSize().then(if (nav.ask != null) Modifier.blur(8.dp) else Modifier)) {
                Box(Modifier.weight(1f)) {
                    PlayerScreen()
                    Tab.entries.forEach { tab ->
                        Slide(nav.open && nav.tab == tab, room, { nav.open = false }) {
                            tabs.SaveableStateProvider(tab) {
                                when (tab) { Tab.ERAS -> ErasScreen(); Tab.SEARCH -> SearchScreen(); Tab.MIX -> MixScreen(); Tab.BOARD -> BoardScreen(); Tab.LIBRARY -> LibraryScreen() }
                            }
                        }
                    }
                    Slide(nav.settings, room, { nav.settings = false }) { if (nav.customize == null) SettingsScreen() else CustomizeScreen() }
                    Slide(nav.queue, room, { nav.queue = false }) { QueueScreen() }
                    Slide(nav.lyrics, room, { nav.lyrics = false }) { LyricsScreen() }
                    androidx.compose.animation.AnimatedVisibility(small, Modifier.align(Alignment.BottomCenter), enter = slideInVertically(tween(200)) { it } + fadeIn(tween(200)), exit = slideOutVertically(tween(200)) { it } + fadeOut(tween(200))) { SmallPlayer() }
                    Messages(Modifier.align(Alignment.BottomCenter).padding(bottom = if (small) 78.dp else 16.dp))
                }
                TabBar(nav)
            }
            if (design.pencils != null) Pencils()
            design.editing?.let { slot -> key(slot) { ButtonEditor(slot) } }
            design.picking?.let { ColorBox(it) { design.picking = null } }
            nav.ask?.let { ask -> AskBox(ask) { nav.ask = null } }
            nav.wrapped?.let { WrappedScreen(it) { nav.wrapped = null } }
            EditMaker()
            nav.editing?.let { EditorScreen(it) { nav.editing = null } }
        }
        Sheets()
    }
}

@Composable private fun TabBar(nav: Nav) = Row(Modifier.fillMaxWidth().background(look.chrome.copy(alpha = .94f)).drawBehind { drawRect(Color.White.copy(alpha = .1f), size = androidx.compose.ui.geometry.Size(size.width, 1.dp.toPx())) }.navigationBarsPadding().height(57.dp)) {
    Tab.entries.forEach { tab ->
        val on = nav.open && nav.tab == tab
        val tint = if (on) look.accent else look.dim
        Column(Modifier.weight(1f).fillMaxHeight().press(role = Role.Tab) { nav.pick(tab) }.testTag("tab-${tab.label}").semantics { selected = on }, Arrangement.spacedBy(3.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
            Pic(tab.icon, 23.dp, tint, slot = if (tab == Tab.MIX) "mix" else slotOf(tab.icon), off = !on)
            Text(tab.label, color = tint, style = type(10.5, 600, .1), maxLines = 1)
        }
    }
}

@Composable private fun SmallPlayer() {
    val nav = LocalNav.current
    val song = model.current ?: return
    val part by produceState(0f, song, model.playing) { while (true) { value = (model.position / model.seconds.coerceAtLeast(1.0)).toFloat().coerceIn(0f, 1f); delay(500) } }
    val done = look.text
    Row(Modifier.padding(8.dp, 0.dp, 8.dp, 6.dp).shadow(15.dp, RoundedCornerShape(14.dp)).background(look.dialog.copy(alpha = .92f), RoundedCornerShape(14.dp)).border(1.dp, look.hair, RoundedCornerShape(14.dp)).drawWithContent {
        drawContent()
        val from = 12.dp.toPx(); val wide = size.width - from * 2; val y = size.height - 2.dp.toPx()
        drawLine(Color.White.copy(alpha = .12f), Offset(from, y), Offset(from + wide, y), 2.dp.toPx(), StrokeCap.Round)
        drawLine(done, Offset(from, y), Offset(from + wide * part, y), 2.dp.toPx(), StrokeCap.Round)
    }.height(56.dp).padding(end = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        Row(Modifier.weight(1f).press("Open the player") { nav.home() }.testTag("mini").padding(start = 7.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
            Cover(song.era, model.coverFor(song.era, song), Modifier.size(42.dp), model.movingFor(song.era, song.artist), 7.dp)
            Column(Modifier.weight(1f)) {
                Text(songHeading(song, model.titles), style = type(14, 600, -.2), maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(song.era, color = look.muted, style = type(12.5), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        Box(Modifier.size(44.dp).press { model.playPause() }, Alignment.Center) { PlayFace(40.dp, 24.dp, small = true) }
        Box(Modifier.size(44.dp).press { model.next() }, Alignment.Center) { Pic(R.drawable.i_next_song, 24.dp, label = "Next song") }
    }
}

@Composable private fun Messages(modifier: Modifier) {
    val toast = model.toast
    LaunchedEffect(toast) { if (toast != null) { delay(if (toast.action != null) 6000 else 3000); if (model.toast === toast) model.toast = null } }
    AnimatedVisibility(toast != null, modifier, enter = fadeIn(tween(120)), exit = fadeOut(tween(120))) {
        val shown = remember { toast } ?: return@AnimatedVisibility
        val now = toast ?: shown
        val shape = RoundedCornerShape(14.dp)
        Row(Modifier.padding(horizontal = 16.dp).widthIn(max = 400.dp).background(look.raised.copy(alpha = 0.96f), shape).border(1.dp, look.hair, shape).padding(horizontal = 16.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            Text(now.text, Modifier.weight(1f, fill = false).padding(vertical = 10.dp), look.text, style = type(13.5, 600))
            if (now.action != null) Box(Modifier.press { model.toast = null; now.run() }.heightIn(min = 44.dp), Alignment.Center) { Text(now.action, color = look.accent, style = type(13.5, 700)) }
        }
    }
}
