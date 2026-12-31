package app.trackerplayer

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.net.Uri
import androidx.annotation.OptIn
import androidx.media3.common.*
import androidx.media3.common.util.UnstableApi
import androidx.media3.database.StandaloneDatabaseProvider
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.datasource.HttpDataSource
import androidx.media3.datasource.cache.CacheDataSource
import androidx.media3.datasource.cache.LeastRecentlyUsedCacheEvictor
import androidx.media3.datasource.cache.SimpleCache
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.exoplayer.upstream.DefaultLoadErrorHandlingPolicy
import androidx.media3.exoplayer.upstream.LoadErrorHandlingPolicy
import androidx.media3.session.DefaultMediaNotificationProvider
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import app.trackerplayer.core.Song
import java.io.File

/** The sound. Holds the song that plays and the one after it, so the next starts at once, also with the screen locked. */
@OptIn(UnstableApi::class)
class Playback(private val context: Context, private val events: Events) {
    interface Events {
        fun songEnded(movedOn: Boolean)
        fun songFailed()
        fun stateChanged()
        fun next()
        fun previous()
    }

    private val retry = object : DefaultLoadErrorHandlingPolicy() {
        override fun getMinimumLoadableRetryCount(dataType: Int) = Int.MAX_VALUE
        override fun getRetryDelayMsFor(info: LoadErrorHandlingPolicy.LoadErrorInfo): Long {
            val error = info.exception
            val status = generateSequence<Throwable>(error) { it.cause }.filterIsInstance<HttpDataSource.InvalidResponseCodeException>().firstOrNull()?.responseCode
            val hopeless = super.getRetryDelayMsFor(info) == C.TIME_UNSET || status in 400..499 && status != 408 && status != 429
            return when {
                hopeless -> C.TIME_UNSET
                context.getSystemService(ConnectivityManager::class.java).activeNetwork == null -> 2000 // no connection: wait for it
                info.errorCount > 4 -> C.TIME_UNSET
                else -> info.errorCount * 1000L
            }
        }
    }

    val looks = Looks(context)
    val tone = Tone(looks::of)
    /** Songs that were played lately, so that they start at once. */
    val cache = SimpleCache(File(context.cacheDir, "songs"), LeastRecentlyUsedCacheEvictor(500L * 1024 * 1024), StandaloneDatabaseProvider(context))

    val player: ExoPlayer = run {
        val web = DefaultHttpDataSource.Factory().setConnectTimeoutMs(10_000).setReadTimeoutMs(20_000).setAllowCrossProtocolRedirects(true)
        val files = CacheDataSource.Factory().setCache(cache).setUpstreamDataSourceFactory(web).setFlags(CacheDataSource.FLAG_IGNORE_CACHE_ON_ERROR)
        ExoPlayer.Builder(context, ToneRenderers(context, tone))
            .setMediaSourceFactory(DefaultMediaSourceFactory(DefaultDataSource.Factory(context, files)).setLoadErrorHandlingPolicy(retry))
            .setAudioAttributes(AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MUSIC).build(), true)
            .setHandleAudioBecomingNoisy(true)
            .setWakeMode(C.WAKE_MODE_NETWORK)
            .build()
    }

    init {
        player.addListener(object : Player.Listener {
            override fun onMediaItemTransition(item: MediaItem?, reason: Int) { if (reason == Player.MEDIA_ITEM_TRANSITION_REASON_AUTO) events.songEnded(movedOn = true) }
            override fun onPlaybackStateChanged(state: Int) { if (state == Player.STATE_ENDED) events.songEnded(movedOn = false) }
            override fun onPlayerError(error: PlaybackException) = events.songFailed()
            override fun onEvents(player: Player, what: Player.Events) = events.stateChanged()
        })
    }

    /** What the lock screen, the notification and headphones control: next and previous follow the app's queue. */
    val remote: Player = object : ForwardingPlayer(player) {
        private val extra = intArrayOf(COMMAND_SEEK_TO_NEXT, COMMAND_SEEK_TO_PREVIOUS, COMMAND_SEEK_TO_NEXT_MEDIA_ITEM, COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM)
        override fun getAvailableCommands() = super.getAvailableCommands().buildUpon().addAll(*extra).build()
        override fun isCommandAvailable(command: Int) = command in extra || super.isCommandAvailable(command)
        override fun seekToNext() = events.next()
        override fun seekToNextMediaItem() = events.next()
        override fun seekToPrevious() = events.previous()
        override fun seekToPreviousMediaItem() = events.previous()
        override fun hasNextMediaItem() = true
        override fun hasPreviousMediaItem() = true
    }

    fun play(item: MediaItem) {
        player.setMediaItem(item)
        player.prepare()
        player.play()
    }

    /** Another file for the song that plays, from [at] seconds on. */
    fun swap(item: MediaItem, at: Double) {
        player.setMediaItem(item, (at * 1000).toLong())
        player.prepare()
    }

    /** Puts a cover on the playing song when it only became known after the song had started. */
    fun dress(item: MediaItem) {
        val now = player.currentMediaItem ?: return
        if (now.mediaId == item.mediaId && now.mediaMetadata.artworkUri != item.mediaMetadata.artworkUri) player.replaceMediaItem(player.currentMediaItemIndex, now.buildUpon().setMediaMetadata(item.mediaMetadata).build())
    }

    /** Loads the following song ahead. */
    fun follow(item: MediaItem?) {
        val at = player.currentMediaItemIndex
        if (player.mediaItemCount == 0) return
        val next = if (at + 1 < player.mediaItemCount) player.getMediaItemAt(at + 1) else null
        if (next?.mediaId != item?.mediaId || next?.localConfiguration?.uri != item?.localConfiguration?.uri) {
            if (at + 1 < player.mediaItemCount) player.removeMediaItems(at + 1, player.mediaItemCount)
            item?.let(player::addMediaItem)
        }
        if (at > 0) player.removeMediaItems(0, at)
    }

    companion object {
        fun item(song: Song, title: String, artist: String, cover: String, file: File?): MediaItem = MediaItem.Builder()
            .setMediaId(song.key).setUri(file?.let(Uri::fromFile) ?: Uri.parse(Site.address(song.link)))
            .setMediaMetadata(MediaMetadata.Builder().setTitle(title).setArtist(artist).setAlbumTitle(song.era)
                .setArtworkUri(cover.takeIf { it.isNotEmpty() }?.let { model.downloads.cover(it)?.let(Uri::fromFile) ?: Uri.parse(Site.address(it)) }).build())
            .build()
    }
}

/** Keeps music going with the app closed, and shows it on the lock screen. */
@OptIn(UnstableApi::class)
class PlaybackService : MediaSessionService() {
    private var session: MediaSession? = null

    override fun onCreate() {
        super.onCreate()
        val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        session = MediaSession.Builder(this, model.playback.remote).setSessionActivity(open).build()
        setMediaNotificationProvider(DefaultMediaNotificationProvider(this).apply { setSmallIcon(R.drawable.ic_note) })
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo) = session

    override fun onDestroy() {
        session?.release() // the player itself lives as long as the app
        session = null
        super.onDestroy()
    }
}
