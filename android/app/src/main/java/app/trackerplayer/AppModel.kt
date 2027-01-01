package app.trackerplayer

import android.app.Application
import android.content.ComponentName
import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import androidx.compose.runtime.*
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import app.trackerplayer.core.*
import kotlinx.coroutines.*
import kotlinx.serialization.json.*
import java.io.File
import java.io.IOException
import java.util.UUID

class TrackerApp : Application() {
    override fun onCreate() {
        super.onCreate()
        model = AppModel(this)
        design = Designer(filesDir, model.scope)
    }
}
lateinit var model: AppModel
    private set

@Immutable class Section(val key: String, val name: String, val gid: String = "")
@Immutable class Artist(val key: String, val name: String, val theme: String, val accent: String, val credits: String, val sections: List<Section>, val sheetId: String = "") {
    val custom get() = sheetId.isNotEmpty()
    /** The same tabs as the site: "All" in front when there is a Released one. */
    val tabs = if (sections.any { it.key == "released" }) listOf(Section("all", "All")) + sections else sections
    val query: String get() {
        if (!custom) return "artist=${encode(key)}"
        val sheet = buildJsonObject { put("name", name); put("sheetId", sheetId); put("sections", sectionList()) }
        return "artist=${encode(key)}&custom=${android.util.Base64.encodeToString(sheet.toString().toByteArray(), android.util.Base64.URL_SAFE or android.util.Base64.NO_WRAP or android.util.Base64.NO_PADDING)}"
    }
    fun sectionList() = JsonArray(sections.map { buildJsonObject { put("key", it.key); put("name", it.name); put("gid", it.gid) } })
}
@Immutable class Playlist(val raw: JsonObject) {
    val id = raw.text("id")
    val name = raw.text("name")
    val songs = (raw["songs"] as? JsonArray).orEmpty().mapNotNull { (it as? JsonObject)?.let(::Song) }
}
@Immutable data class LyricsLook(val cover: Boolean = true, val size: String = "medium", val shimmer: Boolean = true, val sparks: Boolean = true)
@Immutable class Toast(val text: String, val action: String? = null, val run: () -> Unit = {})

enum class Notice(val key: String, val starts: Int) { START("trackerDisclaimerNextSession", 10), RELEASED("trackerReleasedNextSession", 50) }

/** The same list as the site's server-blocked.js. */
private val BLOCKED = Regex("(nine|9)\\W*vicious", RegexOption.IGNORE_CASE)
private fun blockedTracker(name: String, sheetId: String) = sheetId == "16JZhKfPIpxjmGvvmgE8fV8H5LWLMFFvV5yvy6UZJccI" || BLOCKED.containsMatchIn(name)

class AppModel(val app: Application) : Playback.Events {
    val scope = MainScope()
    val site = Site(app)
    val store = Store(app)
    val playback by lazy { Playback(app, this).also { it.tone.set(tone.numbers) } }
    val lastFm = LastFm(app, this)

    // ---- trackers ----
    private var official by mutableStateOf<List<Artist>>(emptyList())
    var artists by mutableStateOf<List<Artist>>(emptyList()); private set
    var artist by mutableStateOf<Artist?>(null); private set
    var section by mutableStateOf("unreleased"); private set
    var photos by mutableStateOf<Map<String, String>>(emptyMap()); private set
    var songs by mutableStateOf<List<Song>>(emptyList()); private set
    var visible by mutableStateOf<List<Song>>(emptyList()); private set
    var eras by mutableStateOf<List<Era>>(emptyList()); private set
    var loading by mutableStateOf(true); private set
    var problem by mutableStateOf<String?>(null); private set
    val covers = mutableStateMapOf<String, Covers>()
    val moving = mutableStateMapOf<String, Map<String, String>>()

    // ---- settings ----
    var rules by mutableStateOf(ShowRules()); private set
    var titles by mutableStateOf(TitleRules()); private set
    var eraSort by mutableStateOf(EraSort.TRACKER); private set
    var playlists by mutableStateOf<List<Playlist>>(emptyList()); private set
    var separate by mutableStateOf(false); private set
    var username by mutableStateOf<String?>(null); private set

    // ---- playing ----
    private val queue = PlayQueue { start(it) }
    var current by mutableStateOf<Song?>(null); private set
    var upNext by mutableStateOf<List<PlayQueue.Item>>(emptyList()); private set
    var shuffle by mutableStateOf(true); private set
    /** The same song over and over. Next still moves on, and then that song loops. */
    var looping by mutableStateOf(false); private set
    var source by mutableStateOf(""); private set
    var mixing by mutableStateOf<List<String>>(emptyList()); private set
    var mixStatus by mutableStateOf(""); private set
    var playing by mutableStateOf(false); private set
    var waiting by mutableStateOf(false); private set
    var seconds by mutableDoubleStateOf(0.0); private set
    var history by mutableStateOf<List<Song>>(emptyList()); private set
    var toast by mutableStateOf<Toast?>(null)
    val lyrics = LyricsModel(this)
    val downloads = Downloads(app, this)
    val edits = Edits(app, this)
    /** Stays on this device: another one has other speakers. */
    var tone by mutableStateOf(SoundSettings.of(store["trackerSound"])); private set
    fun changeTone(new: SoundSettings) { tone = new; playback.tone.set(new.numbers); store["trackerSound"] = new.text }
    /** Every song follows the one that plays now. False when too little of it was heard. */
    fun followSound(): Boolean {
        val song = current
        val look = song?.let { playback.looks.of(it.key) ?: playback.tone.look(it.key) }
        if (song == null || look == null || look[0] <= -50 || look[7] < 20) { say("Play the song you like for 20 seconds first."); return false }
        changeTone(tone.copy(other = look.map { it.toDouble() }, otherName = songHeading(song, titles), style = SoundSettings.EXAMPLE, master = true))
        return true
    }
    var offline by mutableStateOf(app.getSystemService(ConnectivityManager::class.java).activeNetwork == null); private set
    /** Goes up each time the connection comes back, so what failed is tried again. */
    var online by mutableIntStateOf(0); private set
    var lyricsLook by mutableStateOf(LyricsLook()); private set

    private var loadJob: Job? = null
    private var movedOn = false
    private var failures = 0

    init {
        queue.history = { history }
        queue.here = { !offline || downloads.items.isEmpty() || downloads.has(it) }
        store.onChange = { syncSoon() }
        readSettings()
        readLyricsLook()
        section = store["app.section"] ?: "unreleased"
        scope.launch {
            site.saved(ARTISTS)?.let(::useArtists)
            launch { refreshArtists() }
            launch { history = withContext(Dispatchers.Default) { readSongs(store["trackerRecentlyPlayed"]) } }
            launch { login() }
            launch { countListening() }
            downloads.run()
        }
        app.getSystemService(ConnectivityManager::class.java).registerDefaultNetworkCallback(object : ConnectivityManager.NetworkCallback() {
            private var away = offline
            private fun changed() { offline = away; queue.hereChanged(); queueChanged() }
            override fun onLost(network: Network) { away = true; scope.launch { changed() } }
            override fun onAvailable(network: Network) {
                if (!away) return
                away = false
                scope.launch { changed(); online++; edits.tryAgain(); downloads.run(); refreshArtists(); load(); artist?.let(::loadCovers) }
            }
        })
    }

    fun say(text: String, action: String? = null, run: () -> Unit = {}) { toast = Toast(text, action, run) }
    private fun list(key: String) = runCatching { Json.parseToJsonElement(store[key] ?: "[]").jsonArray }.getOrDefault(JsonArray(emptyList()))
    private fun names(key: String) = list(key).mapNotNull { (it as? JsonPrimitive)?.contentOrNull }
    private fun readSongs(text: String?) = runCatching { Json.parseToJsonElement(text ?: "[]").jsonArray.map { Song(it.jsonObject) } }.getOrDefault(emptyList())

    // ================================================================ settings

    private fun readSettings() {
        rules = ShowRules(store.flag("trackerHideSnippets"), store.flag("trackerHidePartial"), store.flag("trackerShowUnavailable"), store.flag("trackerHideReleased"))
        val parts = runCatching { Json.parseToJsonElement(store["trackerTitleParts"] ?: "{}").jsonObject }.getOrDefault(JsonObject(emptyMap()))
        titles = TitleRules(TITLE_PARTS.associate { it.id to ((parts[it.id] as? JsonPrimitive)?.booleanOrNull ?: it.on) }, store.flag("trackerHideEmoji"))
        eraSort = EraSort.of(store["trackerEraSort"])
        if (queue.eraSort != eraSort) queue.sortEra(eraSort)
        separate = store.flag("trackerSeparateData")
        readPlaylists()
        arrange()
    }

    fun setFlag(key: String, on: Boolean) {
        store[key] = on
        val before = rules
        readSettings()
        if (rules != before) sortOut(songs)
    }

    fun setTitlePart(id: String, on: Boolean) {
        val parts = runCatching { Json.parseToJsonElement(store["trackerTitleParts"] ?: "{}").jsonObject }.getOrDefault(JsonObject(emptyMap()))
        store["trackerTitleParts"] = JsonObject(titles.on.mapValues { JsonPrimitive(it.value) } + parts + (id to JsonPrimitive(on))).toString()
        readSettings()
        follow()
    }

    private fun readLyricsLook() {
        val saved = runCatching { Json.parseToJsonElement(store["trackerLyricsLook"] ?: "{}").jsonObject }.getOrNull() ?: return
        fun on(key: String) = (saved[key] as? JsonPrimitive)?.booleanOrNull ?: true
        lyricsLook = LyricsLook(on("cover"), saved.text("size").ifEmpty { "medium" }, on("shimmer"), on("sparks"))
    }
    /** What the listener picks. It belongs to the design that follows an account. */
    fun changeLyricsLook(next: LyricsLook) { keepLyricsLook(next); design.edit { it } }
    /** What the account says. */
    fun follow(new: DesignLyrics) = lyricsLook.let { keepLyricsLook(LyricsLook(new.cover ?: it.cover, new.size ?: it.size, new.shimmer ?: it.shimmer, new.sparks ?: it.sparks)) }
    val hasLyricsLook get() = store["trackerLyricsLook"] != null
    val designLyrics get() = lyricsLook.run { DesignLyrics(cover, size, shimmer, sparks) }
    private fun keepLyricsLook(next: LyricsLook) {
        lyricsLook = next
        store["trackerLyricsLook"] = buildJsonObject { put("cover", next.cover); put("size", next.size); put("shimmer", next.shimmer); put("sparks", next.sparks) }.toString()
    }

    // ================================================================ trackers

    private fun readArtist(it: JsonObject) = Artist(it.text("key"), it.text("name"), it.text("theme").ifEmpty { "green" }, it.text("accent"), it.text("credits"),
        (it["sections"] as? JsonArray).orEmpty().map { part -> part.jsonObject.let { s -> Section(s.text("key"), s.text("name"), s.text("gid")) } }, it.text("sheetId"))

    private fun useArtists(text: String) {
        official = runCatching { Json.parseToJsonElement(text).jsonObject.getValue("artists").jsonArray.map { readArtist(it.jsonObject) } }.getOrNull() ?: return
        arrange()
        if (artist == null) {
            val wanted = store["app.artist"] ?: store["trackerDefaultArtist"]
            (artists.find { it.key == wanted } ?: artists.firstOrNull())?.let { open(it, section) }
        }
    }

    private suspend fun refreshArtists() {
        try {
            site.newer(ARTISTS)?.let(::useArtists)
            runCatching { Json.parseToJsonElement(site.saved(PHOTOS) ?: "{}").jsonObject }.getOrNull()?.let(::usePhotos)
            site.newer(PHOTOS)?.let { usePhotos(Json.parseToJsonElement(it).jsonObject) }
        } catch (err: IOException) {
            if (official.isEmpty()) { loading = false; problem = "Can't reach the tracker site. Check your connection." }
        } catch (err: IllegalArgumentException) { }
    }
    private fun usePhotos(data: JsonObject) { photos = (data["photos"] as? JsonObject)?.mapValues { (it.value as? JsonPrimitive)?.contentOrNull ?: "" } ?: return }

    val customTrackers get() = list("trackerCustomArtists").mapNotNull { runCatching { readArtist(it.jsonObject) }.getOrNull() }.filter { CUSTOM_KEY.matches(it.key) && it.custom && it.sections.isNotEmpty() && !blockedTracker(it.name, it.sheetId) }
    val hiddenCount get() = names("trackerHiddenArtists").size

    private fun arrange() {
        if (official.isEmpty()) return
        val hidden = names("trackerHiddenArtists").toSet()
        val all = (official.filter { it.key !in hidden } + customTrackers).ifEmpty { official.take(1) }
        val order = names("trackerArtistOrder").withIndex().associate { it.value to it.index }
        artists = all.sortedBy { order[it.key] ?: Int.MAX_VALUE }
        artist?.let { open -> artists.find { it.key == open.key }.let { if (it == null) open(artists[0], "unreleased") else artist = it } }
    }

    fun moveArtist(from: Int, to: Int) {
        if (from !in artists.indices || to !in artists.indices) return
        store["trackerArtistOrder"] = JsonArray(artists.map { it.key }.toMutableList().apply { add(to, removeAt(from)) }.map(::JsonPrimitive)).toString()
        arrange()
    }
    fun resetOrder() { store["trackerArtistOrder"] = "[]"; arrange(); say("Tracker order reset") }
    fun removeArtist(gone: Artist) {
        if (artists.size < 2) return say("Keep at least one tracker in the list.")
        if (gone.custom) store["trackerCustomArtists"] = JsonArray(list("trackerCustomArtists").filter { (it as? JsonObject)?.text("key") != gone.key }).toString()
        else store["trackerHiddenArtists"] = JsonArray((names("trackerHiddenArtists") + gone.key).distinct().map(::JsonPrimitive)).toString()
        arrange()
    }
    fun showRemoved() { store["trackerHiddenArtists"] = "[]"; arrange(); say("Removed trackers are back") }
    val firstTracker get() = trackerChange.let { store["trackerDefaultArtist"] ?: "yeat" }
    private var trackerChange by mutableIntStateOf(0)
    fun startWith(key: String) { store["trackerDefaultArtist"] = key; trackerChange += 1; say("${artists.find { it.key == key }?.name} opens first from now on") }

    /** Null when the tracker was added, otherwise what is wrong with it. */
    suspend fun addTracker(name: String, link: String, tabs: List<Pair<String, String>>, key: String?): String? {
        fun sheet(text: String) = Regex("""/spreadsheets/d/([A-Za-z0-9_-]{20,100})""").find(text)?.groupValues?.get(1) ?: text.trim().takeIf { Regex("[A-Za-z0-9_-]{20,100}").matches(it) }
        fun gid(text: String) = Regex("""[#&?]gid=(\d{1,12})""").find(text)?.groupValues?.get(1)
        if (name.isBlank()) return "Give the tracker a name."
        val sheetId = sheet(link) ?: return "That doesn't look like a Google Sheets link."
        if (blockedTracker(name, sheetId)) return "This tracker can't be added to Tracker Player."
        val sections = mutableListOf<Section>()
        tabs.filter { it.second.isNotBlank() }.forEachIndexed { i, (label, address) ->
            val title = label.trim().ifEmpty { "Tab ${i + 1}" }
            if (sheet(address) != null && sheet(address) != sheetId) return "\"$title\" links to a different sheet."
            val id = gid(address) ?: return "The link for \"$title\" needs the gid= part. Open that tab in Google Sheets and copy the address again."
            var short = title.lowercase().replace(Regex("[^a-z0-9]+"), "").take(40).ifEmpty { "tab${i + 1}" }
            while (sections.any { it.key == short }) short += "x"
            sections += Section(short, title, id)
        }
        if (sections.isEmpty()) sections += Section("unreleased", "Unreleased", gid(link) ?: return "Add at least one tab link.")
        val added = Artist(key ?: "c_${UUID.randomUUID().toString().replace("-", "").take(10)}", name.trim(), "green", "", "", sections, sheetId)
        val reply = site.send("/songs?${added.query}&section=${encode(sections[0].key)}")
        val found = runCatching { Json.parseToJsonElement(reply.text).jsonArray.size }.getOrNull()
        if (!reply.ok || found == null) return "Couldn't open that sheet. Make sure it's shared as \"Anyone with the link\"."
        if (found == 0) return "Couldn't find songs in \"${sections[0].name}\". Make sure the sheet is shared as \"Anyone with the link\" and the tab link is right."
        val entry = buildJsonObject { put("key", added.key); put("name", added.name); put("sheetId", sheetId); put("sections", added.sectionList()) }
        store["trackerCustomArtists"] = JsonArray(list("trackerCustomArtists").filter { (it as? JsonObject)?.text("key") != added.key } + entry).toString()
        arrange()
        open(artists.first { it.key == added.key }, sections[0].key)
        return null
    }

    fun open(next: Artist, tab: String = "unreleased") {
        val picked = (next.tabs.find { it.key == tab } ?: next.sections.firstOrNull { it.key == "unreleased" } ?: next.sections.firstOrNull())?.key ?: "unreleased"
        val same = artist?.key == next.key
        artist = next
        section = picked
        store["app.artist"] = next.key
        store["app.section"] = picked
        if (!same) pickedEras = emptySet()
        if (!same && separate) readPlaylists()
        songs = emptyList(); visible = emptyList(); eras = emptyList()
        queue.leaveEra()
        load()
        loadCovers(next)
    }

    fun load() {
        val from = artist ?: return scope.launch { loading = true; problem = null; refreshArtists() }.let { }
        val tab = section
        loadJob?.cancel()
        loading = true
        problem = null
        loadJob = scope.launch {
            val path = "/songs?${from.query}&section=${encode(tab)}"
            site.saved(path)?.let { sortOut(withContext(Dispatchers.Default) { readSongs(it) }) }
            try {
                site.newer(path) { it.startsWith("[") }?.let { sortOut(withContext(Dispatchers.Default) { readSongs(it) }) }
            } catch (err: IOException) {
                if (songs.isEmpty()) problem = "Couldn't load ${from.name}. Check your connection."
                else say("Showing the saved list. ${from.name} can't be refreshed right now.")
            }
            loading = false
        }
    }

    private var sorting = 0
    private fun sortOut(list: List<Song>) {
        songs = list
        edits.learn(list)
        val rule = rules
        val turn = ++sorting
        scope.launch {
            val (shown, found) = withContext(Dispatchers.Default) { rule.visible(list).let { it to erasOf(it) } }
            if (turn != sorting) return@launch
            visible = shown
            eras = found
            queue.setSongs(list, rule)
            queueChanged()
        }
    }

    // ================================================================ covers

    private val loadingCovers = HashSet<String>()
    private fun links(value: JsonElement?) = (value as? JsonObject).orEmpty().mapNotNull { (era, link) -> (link as? JsonPrimitive)?.contentOrNull?.takeIf { it.isNotEmpty() }?.let { era to it } }.toMap()

    fun loadCovers(from: Artist) {
        if (!loadingCovers.add(from.key)) return
        scope.launch {
            val own = if (from.key == "yeat") "/cover-links.json" else "/cover-links-${from.key}.json"
            var hand = emptyMap<String, String>()
            fun use(text: String?) = text?.let { runCatching { Json.parseToJsonElement(it).jsonObject }.getOrNull() }?.also { covers[from.key] = Covers(links(it["covers"]), hand); current?.let { song -> playback.dress(item(song)) } }
            if (!from.custom) hand = site.saved(own)?.let { runCatching { Json.parseToJsonElement(it).jsonObject }.getOrNull() }?.let { links(it["covers"] ?: it) } ?: hand
            use(site.saved("/covers?${from.query}"))
            if (!from.custom) runCatching { site.newer(own) { it.startsWith("{") } }.getOrNull()?.let { runCatching { Json.parseToJsonElement(it).jsonObject }.getOrNull() }?.let {
                hand = links(it["covers"] ?: it)
                covers[from.key] = Covers(covers[from.key]?.found.orEmpty(), hand)
                current?.let { song -> playback.dress(item(song)) }
            }
            launch {
                val reply = site.send("/animated-covers?${from.query}")
                if (reply.ok) moving[from.key] = links(reply.json["covers"])
            }
            // the site reads some covers out of the sheet after the first question: ask again until it has them
            for (attempt in 1..20) {
                val reply = try { site.newer("/covers?${from.query}") { "\"pending\":true" !in it } } catch (err: IOException) { break }
                val answer = use(reply) ?: break
                if ((answer["pending"] as? JsonPrimitive)?.booleanOrNull != true) break
                delay(minOf(1500L * attempt, 6000))
            }
            loadingCovers -= from.key
        }
    }

    private fun sectionKey(owner: Artist, song: Song) = owner.sections.find { it.name == song.section }?.key ?: "unreleased"
    fun songLink(song: Song): String {
        val owner = artists.find { it.key == song.artist } ?: artist ?: return Site.HOME
        val section = sectionKey(owner, song)
        val id = PILLOWS.find(song.pillowsId.ifEmpty { song.originalLink })?.value
        return "${Site.HOME}/?" + listOfNotNull("artist" to owner.key, ("section" to section).takeIf { section != "unreleased" }, id?.let { "id" to it }, "song" to stripEmoji(song.name)).joinToString("&") { "${it.first}=${encode(it.second)}" }
    }
    val trackerLink get() = "${Site.HOME}/?artist=${encode(artist?.key ?: "")}"

    // ---------------------------------------------------------------- the site's notices and donations

    var donate by mutableStateOf<String?>(null); private set
    var donateText = ""; private set
    suspend fun askAboutDonations() {
        val reply = site.send("/donate-config")
        if (!reply.ok || !reply.json.text("url").startsWith("https://")) return
        val cost = reply.json.text("monthlyCost").toDoubleOrNull() ?: 0.0
        val raised = reply.json.text("raised").toDoubleOrNull() ?: 0.0
        fun plain(sum: Double) = if (sum % 1 == 0.0) "${sum.toInt()}" else "$sum"
        donateText = if (cost > 0) "This site is free with no ads. Keeping it online costs about $${plain(cost)} a month, which I pay myself. If you get use out of it and want to chip in, it all goes to hosting.\n\nThis month: $${plain(raised)} of $${plain(cost)}"
            else "This site is free with no ads, and hosting is free right now. If you get use out of it and want to chip in, it helps cover costs if that ever changes."
        donate = reply.json.text("url")
    }
    private fun number(key: String) = store[key]?.toIntOrNull() ?: 0
    fun countStart() { store["trackerSessionCount"] = "${number("trackerSessionCount") + 1}" }
    fun wants(notice: Notice) = (notice == Notice.START || artist?.sections?.any { it.key == "released" } == true) && number("trackerSessionCount") >= number(notice.key)
    /** "Don't show this again" keeps a notice away for a number of starts, as on the site. */
    fun seen(notice: Notice, hide: Boolean) { store[notice.key] = if (hide) "${number("trackerSessionCount") + notice.starts}" else "0" }

    fun goToEra(song: Song, nav: Nav) {
        val owner = artists.find { it.key == song.artist } ?: artist ?: return
        if (owner.key != artist?.key || eras.none { it.name == song.era }) open(owner, sectionKey(owner, song))
        nav.showEra(song.era)
    }

    fun coverFor(era: String, song: Song?): String = (covers[song?.artist?.ifEmpty { null } ?: artist?.key]?.of(era, song) ?: "").ifEmpty { song?.let(downloads::coverUrl) ?: "" }
    fun movingFor(era: String, owner: String?): String = moving[owner?.ifEmpty { null } ?: artist?.key]?.let { movingCoverFor(it, era) } ?: ""
    fun artistOf(song: Song) = song.artistName.ifEmpty { artist?.name ?: "" }

    // ================================================================ playing

    private fun item(song: Song) = Playback.item(song, songHeading(song, titles), artistOf(song), coverFor(song.era, song), edits.file(song) ?: downloads.file(song))

    private var controller: com.google.common.util.concurrent.ListenableFuture<MediaController>? = null
    /** The service is what lets the music go on with the app closed. */
    fun connect() {
        if (controller == null) controller = MediaController.Builder(app, SessionToken(app, ComponentName(app, PlaybackService::class.java))).buildAsync()
    }

    private fun start(song: Song) {
        tellListened(seconds > 0 && lastAt > seconds - 3)
        current?.let { playback.looks.learn(it.key, playback.tone.look(it.key), seconds) }
        current = song
        seconds = trackSeconds(song.length).toDouble()
        freshPlay(song)
        if (movedOn) movedOn = false else { connect(); playback.play(item(song)) }
        artists.find { it.key == song.artist }?.let { if (it.key !in covers) loadCovers(it) }
        lyrics.songChanged(song)
        queueChanged()
        edits.learn(listOf(song))
        edits.make()
    }

    /** The line over the player. */
    val playingFrom get() = place ?: "Playing from $sectionName"
    private var place by mutableStateOf<String?>(null)
    private val sectionName get() = artist?.tabs?.find { it.key == section }?.name ?: "Tracker"

    private fun freshPlay(song: Song) {
        play = null; told = 0
        listened = 0.0; counted = false; lastAt = 0.0
        lastFm.started(song)
    }
    private fun follow() = playback.follow((if (looping) current else queue.upNext)?.let(::item))
    private fun queueChanged() {
        upNext = queue.items
        shuffle = queue.shuffle
        if (queue.mix.isEmpty()) mixing = emptyList()
        source = queue.playlist?.second ?: if (mixing.isNotEmpty()) "Mix" else queue.era ?: sectionName
        place = queue.playlist?.let { "Playing from ${it.second}" } ?: if (mixing.isNotEmpty()) "Playing from your mix" else queue.era?.let { "$sectionName · $it" }
        if (current != null) follow()
    }
    private fun change(run: PlayQueue.() -> Unit) { queue.run(); queueChanged() }

    override fun songEnded(movedOn: Boolean) {
        remember()
        failures = 0
        val again = current
        if (looping && again != null) {
            tellListened(true)
            freshPlay(again)
            if (!movedOn) playback.play(item(again))
            return queueChanged()
        }
        this.movedOn = movedOn
        queue.next()
        this.movedOn = false
        queueChanged()
    }

    override fun songFailed() {
        val failed = current ?: return
        failures += 1
        if (failures > 10) { say("Songs won't load right now. Try again in a moment.", "Retry") { failures = 0; playback.player.prepare(); playback.player.play() }; return }
        say("${songHeading(failed, titles)} couldn't be loaded, so it was skipped.")
        queue.next()
        queue.forgetLast()
        queueChanged()
    }

    override fun stateChanged() {
        val player = playback.player
        playing = player.playWhenReady && player.playbackState != Player.STATE_ENDED && player.playbackState != Player.STATE_IDLE
        waiting = playing && player.playbackState == Player.STATE_BUFFERING
        if (player.duration > 0) seconds = player.duration / 1000.0
        if (player.isPlaying) failures = 0
    }

    /** After an edit: the song that plays goes on at the same place, [at] in its file. */
    fun editChanged(at: Double?) {
        val song = current
        if (at != null && song != null) {
            val edit = edits.of(song)
            val start = edit?.fromFile(at) ?: at
            playback.swap(item(song), if (edit != null && start >= edit.plays - 1) 0.0 else start)
        }
        queueChanged()
    }
    /** Where the song is in its own file, which is what lyrics are timed for. */
    val filePosition get() = edits.of(current)?.toFile(position) ?: position
    val fileSeconds get() = edits.of(current)?.length ?: seconds
    fun seekInFile(to: Double) = seek(edits.of(current)?.fromFile(to) ?: to)

    val position get() = if (current == null) 0.0 else playback.player.currentPosition / 1000.0
    fun seek(to: Double) = playback.player.seekTo((to.coerceIn(0.0, maxOf(seconds - 0.2, 0.0)) * 1000).toLong())
    fun playPause() {
        val player = playback.player
        when {
            current == null -> change { playAll(emptyList(), shuffle) }
            player.playbackState == Player.STATE_IDLE -> { player.prepare(); player.play() }
            player.playWhenReady -> player.pause()
            else -> player.play()
        }
    }
    override fun next() { if (!queue.next()) say("Nothing else here can be played."); queueChanged() }
    override fun previous() { if (position > 3) seek(0.0) else if (!queue.previous()) seek(0.0); queueChanged() }

    fun playAll(era: String?, shuffled: Boolean) = change { playAll(listOfNotNull(era), shuffled) }
    /** The eras ticked on the Eras page, until the app is closed or another tracker opens. */
    fun sortEra(key: String) { store["trackerEraSort"] = key; eraSort = EraSort.of(key); queue.sortEra(eraSort); queueChanged() }
    var pickedEras by mutableStateOf(emptySet<String>())
    fun shufflePicked() = change { playAll(this@AppModel.eras.map { it.name }.filter { it in pickedEras }, true) }
    /** Whether a song can be had now. Says so when it can't. */
    private fun reach(song: Song): Boolean {
        if (!offline || downloads.items.isEmpty() || downloads.has(song)) return true
        say("No connection, and this song isn't downloaded.")
        return false
    }
    fun playInEra(era: String, song: Song) { if (reach(song)) change { playFromEra(era, song) } }
    fun playOne(song: Song) { if (reach(song)) change { playSong(song) } }
    fun playFrom(list: Playlist, song: Song?, shuffled: Boolean? = null) { if (song == null || reach(song)) change { playPlaylist(list.id, list.name, list.songs, song, shuffled) } }
    fun toggleShuffle() {
        val order = queue.playlist?.let { (id) -> if (id == DOWNLOADS) downloads.items.map { it.song } else playlists.find { it.id == id }?.songs }.orEmpty()
        change { setShuffle(!shuffle, order) }
        say(if (shuffle) "Shuffle on" else "Shuffle off, playing in order")
    }
    fun toggleLoop() {
        looping = !looping
        queueChanged()
        say(if (looping) "Looping this song" else "Loop off")
    }
    fun playNext(song: Song) { change { add(song, next = true) }; say("${songHeading(song, titles)} plays next") }
    fun addToQueue(song: Song) { change { add(song) }; say("Added to the queue") }
    fun playAt(index: Int) = change { playAt(index) }
    fun removeAt(index: Int) {
        val item = upNext.getOrNull(index) ?: return
        change { remove(index) }
        say("Removed ${songHeading(item.song, titles)}", "Undo") { change { restore(item, index) } }
    }
    fun moveInQueue(from: Int, to: Int) = change { move(from, to) }
    fun clearManual() = change { clearManual() }

    fun startMix(keys: Set<String>) {
        val picked = artists.filter { it.key in keys }
        store["trackerMixArtists"] = JsonArray(picked.map { JsonPrimitive(it.key) }).toString()
        mixStatus = "Loading trackers…"
        scope.launch {
            var failed = 0
            val slots = kotlinx.coroutines.sync.Semaphore(4)
            val pool = picked.map { from -> async {
                slots.acquire()
                try {
                    val path = "/songs?${from.query}&section=all"
                    val fresh = try { site.newer(path) { it.startsWith("[") } } catch (err: IOException) { null }
                    val text = fresh ?: site.saved(path)
                    if (text == null) failed += 1
                    withContext(Dispatchers.Default) { readSongs(text) }
                } finally { slots.release() }
            } }.awaitAll().flatten()
            if (pool.none(rules::playable)) { mixStatus = if (failed > 0) "Could not load those trackers." else "Nothing playable in that selection."; return@launch }
            mixing = picked.map { it.name }
            change { startMix(pool) }
            mixStatus = "Playing ${queue.mix.size} songs from ${picked.size} ${if (picked.size == 1) "tracker" else "trackers"}" + if (failed > 0) ", $failed could not load" else ""
        }
    }
    fun stopMix() { mixing = emptyList(); change { stopMix() }; mixStatus = "" }
    val mixPicked get() = names("trackerMixArtists").toSet()

    private fun remember() {
        val song = current ?: return
        saveHistory((listOf(Song(JsonObject(song.raw + ("playedAt" to JsonPrimitive(System.currentTimeMillis()))))) + history.filter { it != song }).take(100))
    }
    fun saveHistory(list: List<Song>) {
        history = list
        scope.launch(Dispatchers.Default) { store["trackerRecentlyPlayed"] = JsonArray(list.map { it.raw }).toString() }
    }

    private var listened = 0.0
    private var counted = false
    private var lastAt = 0.0
    /** A play counts for the leaderboards after 30 seconds of real listening. */
    private suspend fun countListening() {
        while (true) {
            delay(1000)
            if (!playing || waiting) continue
            val at = position
            val step = at - lastAt
            lastAt = at
            if (step > 0 && step < 3) listened += step
            lastFm.tick(at, seconds)
            val song = current ?: continue
            if (counted && listened - told >= 60) tellListened(false)
            if (counted || listened < 30 || username == null) continue
            counted = true
            told = listened.toInt()
            play = scope.async { site.send("/api/plays", buildJsonObject { put("artist", song.artist); put("era", song.era); put("song", song.key); put("listened", told) }).json.text("play").toLongOrNull() }
        }
    }
    /** The number the site gave the counted play, and the seconds it knows of. */
    private var play: Deferred<Long?>? = null
    private var told = 0
    /** Tells the site how long a counted play went on, for the minutes in Wrapped. */
    private fun tellListened(done: Boolean) {
        val one = play ?: return
        if (listened.toInt() == told && !done) return
        told = listened.toInt()
        val heard = told
        scope.launch { one.await()?.let { number -> site.send("/api/plays/heard", buildJsonObject { put("play", number); put("seconds", heard); put("done", done) }) } }
    }

    // ================================================================ playlists

    private val playlistKey get() = if (!separate || artist?.key == "yeat" || artist == null) "trackerPlaylists" else "trackerPlaylists:${artist!!.key}"
    private fun readPlaylists() { playlists = list(playlistKey).mapNotNull { (it as? JsonObject)?.let(::Playlist) }.filter { it.id.isNotEmpty() } }
    private fun savePlaylists(list: List<JsonObject>) { store[playlistKey] = JsonArray(list).toString(); readPlaylists() }
    private fun editPlaylist(id: String, edit: (JsonObject) -> JsonObject) = savePlaylists(playlists.map { if (it.id == id) edit(it.raw) else it.raw })
    private fun withSongs(raw: JsonObject, songs: List<Song>) = JsonObject(raw + ("songs" to JsonArray(songs.map { it.raw })))

    fun makePlaylist(name: String, songs: List<Song> = emptyList()): String {
        val id = "pl_${System.currentTimeMillis().toString(36)}_${UUID.randomUUID().toString().take(5)}"
        savePlaylists(listOf(buildJsonObject { put("id", id); put("name", name.trim()); put("createdAt", System.currentTimeMillis()); put("songs", JsonArray(songs.map { it.raw })) }) + playlists.map { it.raw })
        return id
    }
    fun renamePlaylist(id: String, name: String) = editPlaylist(id) { JsonObject(it + ("name" to JsonPrimitive(name.trim()))) }
    fun deletePlaylist(gone: Playlist) {
        val before = playlists.map { it.raw }
        savePlaylists(before.filter { it.text("id") != gone.id })
        say("Deleted ${gone.name}", "Undo") { savePlaylists(before) }
    }
    fun addTo(list: Playlist, song: Song) {
        if (song in list.songs) return say("Already in ${list.name}")
        editPlaylist(list.id) { withSongs(it, list.songs + song) }
        say("Added to ${list.name}")
    }
    fun removeFrom(list: Playlist, song: Song) {
        val before = list.songs
        editPlaylist(list.id) { withSongs(it, before - song) }
        say("Removed from ${list.name}", "Undo") { editPlaylist(list.id) { withSongs(it, before) } }
    }

    /** A code (six characters) for a friend, or what went wrong. */
    suspend fun share(list: Playlist): Pair<String, String>? {
        if (list.songs.isEmpty()) { say("Add some songs before sharing."); return null }
        say("Making a code for ${list.name}...")
        val reply = site.send("/api/share", buildJsonObject { putJsonObject("playlist") { put("name", list.name); put("songs", JsonArray(list.songs.map { it.raw })) } })
        val code = reply.json.text("code")
        if (!reply.ok || code.isEmpty()) { say(reply.error); return null }
        app.getSystemService(android.content.ClipboardManager::class.java).setPrimaryClip(android.content.ClipData.newPlainText("Code", code))
        toast = null
        return code to "Send this code to a friend. In their Library they choose \"Got a playlist code from a friend?\" and enter it, and \"${list.name}\" is added to their playlists. It works for ${reply.json.text("expiresInDays")} days. (Copied to your clipboard.)"
    }
    suspend fun getShared(typed: String): String {
        val code = typed.uppercase().filter { it in 'A'..'Z' || it in '0'..'9' }
        if (code.length != 6) return "That code should be six characters."
        val reply = site.send("/api/share/${encode(code)}")
        if (reply.status == 404) return "That code doesn't exist or has expired."
        val shared = reply.json["playlist"] as? JsonObject ?: return reply.error
        val taken = playlists.mapTo(HashSet()) { it.name.lowercase() }
        val name = shared.text("name").ifEmpty { "Shared playlist" }.take(100)
        val free = generateSequence(1) { it + 1 }.map { if (it == 1) name else "$name ($it)" }.first { it.lowercase() !in taken }
        makePlaylist(free, Playlist(shared).songs)
        return "Added \"$free\" to your playlists"
    }
    // ================================================================ account

    private suspend fun login() {
        if (!site.hasSession) return
        val reply = site.send("/api/me")
        if (!reply.ok) { username = store["app.username"]; return }
        username = reply.json.text("username").ifEmpty { null }
        store["app.username"] = username
        if (username != null) { remember(reply.json); sync(); design.follow(); edits.sync() }
    }
    /** The number too: a name can be deleted and taken again. */
    private fun remember(me: JsonObject) { store["app.account"] = "${me.text("id")} ${me.text("username")}" }
    /** Who is logged in, as the design's sync knows them. */
    suspend fun account(): String? {
        if (username != null && store["app.account"] == null) {
            val reply = site.send("/api/me")
            if (reply.ok && reply.json.text("username") == username) remember(reply.json)
        }
        return if (username == null) null else store["app.account"]
    }

    /** Null when it worked. */
    suspend fun enter(name: String, password: String, create: Boolean): String? {
        val reply = site.send(if (create) "/api/auth/register" else "/api/auth/login", buildJsonObject { put("username", name.trim()); put("password", password) })
        if (!reply.ok) return reply.error
        username = reply.json.text("username")
        store["app.username"] = username
        remember(reply.json)
        if (!sync(first = true)) say("Logged in, but your playlists couldn't be fetched yet. They come when the connection is back.")
        scope.launch { design.follow(); edits.sync() }
        return null
    }
    suspend fun logOut() {
        design.save()
        sync()
        design.follow()
        edits.sync()
        site.send("/api/auth/logout", method = "POST")
        username = null
        store["app.account"] = null
        store["app.username"] = null
        store["app.joined"] = null
    }
    suspend fun changePassword(now: String, next: String): String? = site.send("/api/me/password", buildJsonObject { put("current", now); put("next", next) }).let { if (it.ok) null else it.error }
    /** Sends a problem to the people behind the app; null when it arrived. */
    suspend fun report(text: String, contact: String, song: Song?): String? = site.send("/api/reports", buildJsonObject {
        put("text", text); put("contact", contact)
        put("app", "Android app ${BuildConfig.VERSION_NAME}, Android ${android.os.Build.VERSION.RELEASE}, ${android.os.Build.MANUFACTURER} ${android.os.Build.MODEL}")
        if (song != null) putJsonObject("song") { put("name", song.name); put("artist", artistOf(song)); put("era", song.era); put("section", song.section); put("link", song.link); if (song == current) put("at", position) }
    }).let { if (it.ok) null else it.error }
    suspend fun deleteAccount(password: String): String? {
        val reply = site.send("/api/me/delete", buildJsonObject { put("password", password) })
        if (!reply.ok) return reply.error
        username = null
        store["app.account"] = null
        store["app.username"] = null
        store["app.joined"] = null
        return null
    }

    private var syncJob: Job? = null
    private val oneSync = kotlinx.coroutines.sync.Mutex()
    private fun syncSoon() {
        if (username == null) return
        syncJob?.cancel()
        syncJob = scope.launch { delay(1200); withContext(NonCancellable) { sync() } }
    }

    /**
     * The account's data is saved as one piece, so this always reads it first and puts only this device's own changes on top.
     * Nothing is ever sent when reading failed.
     */
    suspend fun sync(first: Boolean = false): Boolean {
        oneSync.lock()
        try {
            val name = username ?: return false
            val reply = site.send("/api/me/data")
            if (reply.status == 401) { username = null; store["app.username"] = null; return false }
            val data = reply.json["data"] as? JsonObject
            if (!reply.ok || data == null) return false
            val empty = (reply.json["updated"] as? JsonPrimitive)?.longOrNull.let { it == null || it == 0L } // nothing saved there yet: this device's copy is the one to keep
            val joining = first || empty || store["app.joined"] != name
            val seen = store.unsent()
            val account = data.mapValues { (it.value as? JsonPrimitive)?.contentOrNull ?: "" }
            val result = store.combined(account, joining)
            if (result != account) {
                val sent = site.send("/api/me/data", buildJsonObject { putJsonObject("data") { result.forEach { (key, value) -> put(key, value) } } }, "PUT")
                if (!sent.ok) return false
            }
            store.replaceSynced(result, seen)
            store.sent(seen)
            store["app.joined"] = name
            val before = rules
            readSettings()
            if (rules != before) sortOut(songs)
            return true
        } finally { oneSync.unlock() }
    }

    fun comeBack() { edits.cameBack(); if (username != null) scope.launch { sync(); design.follow() } }

    companion object {
        private val PILLOWS = Regex("[a-f0-9]{32}", RegexOption.IGNORE_CASE)
        private const val ARTISTS = "/artists"
        private const val PHOTOS = "/artist-pics"
        private val CUSTOM_KEY = Regex("c_[a-z0-9]{4,24}")
    }
}
