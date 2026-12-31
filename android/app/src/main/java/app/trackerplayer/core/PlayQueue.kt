package app.trackerplayer.core

import kotlin.random.Random

private val NOT_OUT = Regex("throwaway|production|other", RegexOption.IGNORE_CASE)

/** What plays next, with the site's rules. Knows nothing about sound: [play] is told what to start. */
class PlayQueue(private val random: Random = Random.Default, private val play: (Song) -> Unit) {
    enum class Origin { MANUAL, PLAYLIST, AUTO }
    class Item(val song: Song, val origin: Origin)

    var rules = ShowRules()
    var songs: List<Song> = emptyList()
        private set
    private var visible: List<Song> = emptyList()
    var items: List<Item> = emptyList()
        private set
    var current: Song? = null
        private set
    var shuffle = true
        private set
    /** The eras the music stays in; empty means all of them. */
    var eras: List<String> = emptyList()
        private set
    val era: String? get() = if (eras.size > 1) "${eras.size} eras" else eras.firstOrNull()
    var playlist: Pair<String, String>? = null
        private set
    var mix: List<Song> = emptyList()
        private set
    /** Newest first; the player keeps the list, previous falls back on it. */
    var history: () -> List<Song> = { emptyList() }
    private var played = HashSet<String>()
    private var dismissed = HashSet<String>()
    private val back = ArrayDeque<Song>()

    /** Everything playable in the place the music comes from. */
    private fun pool(): List<Song> {
        val all = everything()
        if (!shuffle || all.any { it.section != "Released" }) return all
        // the Released tab also lists throwaways and the like, which never came out: only played when there is nothing else
        return all.filterNot { NOT_OUT.containsMatchIn(it.type) }.ifEmpty { all }
    }
    private fun everything(): List<Song> {
        if (mix.isNotEmpty()) return mix.filter(::can)
        val playable = visible.filter(::can)
        if (eras.isEmpty()) return playable
        val inEra = playable.filter { it.era in eras }.ifEmpty { return playable }
        return if (eras.size == 1) eraSort.sorted(inEra) else inEra
    }

    /** Without a connection only what is on this device. */
    var here: (Song) -> Boolean = { true }
    private fun can(song: Song) = rules.playable(song) && here(song)
    /** The connection went or came back. What the listener queued stays and plays once it can. */
    fun hereChanged() { items = items.filter { it.origin != Origin.AUTO || here(it.song) }; fill() }

    private fun only(vararg keep: Origin) { items = items.filter { it.origin in keep } }

    /** Another tracker, section or setting: what was added by hand (or by a playlist) stays. */
    fun setSongs(list: List<Song>, rules: ShowRules) {
        this.rules = rules
        songs = list
        visible = rules.visible(list)
        if (mix.isEmpty()) only(Origin.MANUAL, Origin.PLAYLIST)
        dismissed = HashSet()
        fill()
    }

    fun leaveEra() { eras = emptyList() }

    var eraSort = EraSort.TRACKER
        private set
    /** An era playing in order goes on in the new order. */
    fun sortEra(how: EraSort) {
        eraSort = how
        if (eras.size == 1 && !shuffle && playlist == null) { only(Origin.MANUAL); fill() }
    }

    private fun fill() {
        if (playlist != null || items.size >= SIZE) return
        val pool = pool()
        val taken = items.mapTo(HashSet()) { it.song.key }
        current?.let { taken += it.key }
        val open = pool.filter { it.key !in taken && it.key !in dismissed && (!shuffle || it.key !in played) }.toMutableList()
        val added = mutableListOf<Item>()
        if (shuffle) {
            while (items.size + added.size < SIZE && open.isNotEmpty()) added += Item(open.removeAt(random.nextInt(open.size)), Origin.AUTO)
        } else {
            val order = pool.withIndex().associate { it.value.key to it.index }
            val from = current?.let { order[it.key] } ?: -1
            open.distinctBy { it.key }.sortedBy { Math.floorMod(order.getValue(it.key) - from - 1, pool.size) }.take(SIZE - items.size).forEach { added += Item(it, Origin.AUTO) }
        }
        items = items + added
    }

    private fun start(song: Song, remember: Boolean = true) {
        current?.takeIf { remember }?.let { back.addLast(it); if (back.size > 200) back.removeFirst() }
        current = song
        played += song.key
        items = items.filterNot { it.origin == Origin.AUTO && it.song == song }
        fill()
        play(song)
    }

    fun playSong(song: Song) { if (rules.playable(song)) start(song) }

    /** The song that follows, already chosen, so it can be loaded before it is needed. */
    val upNext: Song? get() = items.firstOrNull { can(it.song) }?.song

    fun next(): Boolean {
        items = items.filter { rules.playable(it.song) }
        items.firstOrNull { here(it.song) }?.let { first ->
            items = items.filter { it !== first }
            start(first.song)
            return true
        }
        if (playlist != null && items.none { it.origin == Origin.PLAYLIST }) exitPlaylist()
        val pool = pool()
        if (pool.isEmpty()) return false
        if (!shuffle) {
            start(pool[(pool.indexOfFirst { it == current } + 1) % pool.size])
            return true
        }
        var open = pool.filter { it.key !in played }
        if (open.isEmpty()) { // every song was heard: start over
            played = HashSet()
            current?.let { played += it.key }
            open = pool.filter { it.key !in played }.ifEmpty { pool }
        }
        start(open[random.nextInt(open.size)])
        return true
    }

    fun previous(): Boolean {
        val song = back.removeLastOrNull() ?: history().firstOrNull { it != current } ?: return false
        start(song, remember = false)
        return true
    }

    /** A song that would not load is not worth going back to. */
    fun forgetLast() { back.removeLastOrNull() }

    private fun exitPlaylist() {
        if (playlist == null) return
        only(Origin.MANUAL, Origin.AUTO)
        playlist = null
    }

    private fun fresh(vararg newEras: String) {
        mix = emptyList()
        exitPlaylist()
        only(Origin.MANUAL)
        dismissed = HashSet()
        played = HashSet()
        eras = newEras.toList()
    }

    fun playAll(eras: List<String>, shuffle: Boolean) {
        fresh(*eras.toTypedArray())
        this.shuffle = shuffle
        val pool = pool()
        if (pool.isNotEmpty()) start(if (shuffle) pool[random.nextInt(pool.size)] else pool[0])
    }

    fun playFromEra(era: String, song: Song) { if (can(song)) { fresh(era); start(song) } }

    fun startMix(pool: List<Song>) {
        val playable = pool.filter(::can)
        if (playable.isEmpty()) return
        fresh()
        mix = playable
        shuffle = true
        start(playable[random.nextInt(playable.size)])
    }

    fun stopMix() {
        mix = emptyList()
        only(Origin.MANUAL, Origin.PLAYLIST)
        played = HashSet()
        fill()
    }

    fun playPlaylist(id: String, name: String, songs: List<Song>, from: Song?, shuffled: Boolean? = null) {
        val playable = songs.filter(::can)
        if (playable.isEmpty()) return
        fresh()
        shuffled?.let { shuffle = it }
        val order = if (from == null) { if (shuffle) playable.shuffled(random) else playable } else {
            val at = max0(playable.indexOf(from))
            val rest = playable.drop(at + 1) + playable.take(at)
            listOf(playable[at]) + if (shuffle) rest.shuffled(random) else rest
        }
        playlist = id to name
        items = items + order.drop(1).map { Item(it, Origin.PLAYLIST) }
        start(order[0])
    }

    /** [order] is the open playlist's own order, needed to put its songs back in line. */
    fun setShuffle(on: Boolean, order: List<Song>) {
        shuffle = on
        if (playlist != null) {
            val rest = items.filter { it.origin == Origin.PLAYLIST }
            val place = order.filter(::can).withIndex().associate { it.value.key to it.index }
            val at = current?.let { place[it.key] } ?: 0
            only(Origin.MANUAL, Origin.AUTO)
            items = items + if (on) rest.shuffled(random) else rest.sortedBy { item -> place[item.song.key]?.let { Math.floorMod(it - at, max1(place.size)) } ?: Int.MAX_VALUE }
        } else {
            only(Origin.MANUAL, Origin.PLAYLIST)
            fill()
        }
    }

    fun add(song: Song, next: Boolean = false) {
        if (!rules.playable(song)) return
        val rest = items.filterNot { it.song == song }
        dismissed -= song.key
        val at = if (next) 0 else rest.indexOfFirst { it.origin != Origin.MANUAL }.let { if (it < 0) rest.size else it }
        items = rest.take(at) + Item(song, Origin.MANUAL) + rest.drop(at)
        fill()
    }

    fun playAt(index: Int) {
        val item = items.getOrNull(index) ?: return
        items = items.drop(index + 1)
        start(item.song)
    }

    fun remove(index: Int) {
        val item = items.getOrNull(index) ?: return
        dismissed += item.song.key
        items = items.filterIndexed { i, _ -> i != index }
        fill()
    }

    /** Undoes [remove]. */
    fun restore(item: Item, index: Int) {
        dismissed -= item.song.key
        val rest = items.filterNot { it.song == item.song }
        val at = minOf(index, rest.size)
        items = rest.take(at) + item + rest.drop(at)
    }

    /** Dragging a row makes it one the listener picked. */
    fun move(from: Int, to: Int) {
        if (from !in items.indices || to !in items.indices || from == to) return
        val list = items.toMutableList()
        list.add(to, Item(list.removeAt(from).song, Origin.MANUAL))
        items = list
    }

    fun clearManual() { only(Origin.PLAYLIST, Origin.AUTO); fill() }

    private fun max0(value: Int) = if (value < 0) 0 else value
    private fun max1(value: Int) = if (value < 1) 1 else value

    companion object { const val SIZE = 10 }
}
