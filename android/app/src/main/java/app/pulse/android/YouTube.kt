package app.pulse.android

import org.schabi.newpipe.extractor.ServiceList
import org.schabi.newpipe.extractor.search.SearchInfo
import org.schabi.newpipe.extractor.services.youtube.linkHandler.YoutubeSearchQueryHandlerFactory
import org.schabi.newpipe.extractor.stream.DeliveryMethod
import org.schabi.newpipe.extractor.stream.StreamInfo
import org.schabi.newpipe.extractor.stream.StreamInfoItem
import android.content.Context
import org.json.JSONObject
import org.schabi.newpipe.extractor.services.youtube.YoutubeJavaScriptPlayerManager
import java.io.File
import java.io.IOException
import java.util.concurrent.CompletableFuture
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Finds a song on YouTube and gets a link to its audio, like the desktop app does with
 * yt-dlp: search YouTube Music's songs and ordinary videos (at the same time), score each
 * result by its title, artist and length, and take the best one's highest-quality audio.
 *
 * To start songs quickly: which video goes with which song is remembered on the phone,
 * links are kept for a while, the next songs are looked up ahead of time, and the same
 * song is never looked up twice at once.
 */
object YouTube {
    /** Song id → the YouTube video picked for it, so playing it again skips the search. */
    private val picked = ConcurrentHashMap<String, String>()

    /** Song id → its audio link and when it was found (links stop working after a few hours). */
    private val links = ConcurrentHashMap<String, Pair<String, Long>>()

    /** Lookups running right now, so asking again waits for the same one. */
    private val running = ConcurrentHashMap<String, CompletableFuture<String>>()

    private val pool = Executors.newFixedThreadPool(4)
    private var file: File? = null
    private val saving = AtomicBoolean(false)

    /** Reads the remembered matches, and gets YouTube ready so the first song starts sooner. */
    fun start(context: Context) {
        val f = File(context.filesDir, "matches.json")
        file = f
        pool.execute {
            runCatching {
                val o = JSONObject(f.readText())
                for (k in o.keys()) picked.putIfAbsent(k, o.getString(k))
            }
            // Fetches YouTube's player code once now instead of during the first song.
            runCatching { YoutubeJavaScriptPlayerManager.getSignatureTimestamp("dQw4w9WgXcQ") }
        }
    }

    private fun saveMatches() {
        val f = file ?: return
        if (!saving.compareAndSet(false, true)) return
        pool.execute {
            Thread.sleep(2000) // several new matches in a row are written once
            saving.set(false)
            runCatching {
                // Keeps the newest few thousand.
                val o = JSONObject()
                picked.entries.toList().takeLast(5000).forEach { (k, v) -> o.put(k, v) }
                val tmp = File(f.parentFile, "matches.json.tmp")
                tmp.writeText(o.toString())
                if (!tmp.renameTo(f)) f.writeText(o.toString())
            }
        }
    }

    fun audioUrl(song: Song): String {
        links[song.id]?.let { (url, at) -> if (System.currentTimeMillis() - at < 2 * 3600_000L) return url }
        val mine = CompletableFuture<String>()
        val job = running.putIfAbsent(song.id, mine) ?: mine
        if (job !== mine) {
            // Already being looked up (ahead of time, most likely): wait for that one.
            return try {
                job.get()
            } catch (e: java.util.concurrent.ExecutionException) {
                throw (e.cause as? IOException) ?: IOException(e.cause?.message ?: "Couldn't get this song.")
            }
        }
        try {
            val url = lookUp(song)
            mine.complete(url)
            return url
        } catch (e: Exception) {
            mine.completeExceptionally(e)
            throw (e as? IOException) ?: IOException(e.message ?: "Couldn't get this song.", e)
        } finally {
            running.remove(song.id, mine)
        }
    }

    private fun lookUp(song: Song): String {
        // A song fix (from the accounts server) or an imported video is named on purpose: not second-guessed.
        val fixed = if (song.onDeezer) Account.fixVideo("dz:" + song.id) else null
        val trusted = song.video ?: fixed
        (trusted ?: picked[song.id])?.let { saved ->
            runCatching { return keep(song, audioOf(saved, if (trusted != null) null else song)) }
            // Gone, or a saved match that turned out to be another song: search again.
            if (trusted == null) forget(song.id)
        }
        var error: Exception? = null
        // If the best video won't play (removed, age-gated, region-locked), try the next ones.
        for (video in find(song).take(3)) {
            try {
                val url = audioOf(video, song)
                picked[song.id] = video
                saveMatches()
                return keep(song, url)
            } catch (e: Exception) {
                if (error == null) error = e
            }
        }
        throw (error as? IOException) ?: IOException("Couldn't play “${song.title}” from YouTube.", error)
    }

    private fun keep(song: Song, url: String): String {
        links[song.id] = url to System.currentTimeMillis()
        return url
    }

    /** The best audio link of a video; with `check`, a video whose title is another song is refused. */
    private fun audioOf(video: String, check: Song?): String {
        val info = StreamInfo.getInfo(ServiceList.YouTube, if (video.startsWith("http")) video else "https://www.youtube.com/watch?v=$video")
        if (check != null && (!Match.titleMatches(check.title, info.name) || Match.unwanted(check.title, info.name))) {
            throw IOException("That video isn't this song.")
        }
        return info.audioStreams
            .filter { it.isUrl && it.deliveryMethod == DeliveryMethod.PROGRESSIVE_HTTP }
            .maxByOrNull { it.averageBitrate }?.content
            ?: throw IOException("YouTube has no audio for this song right now.")
    }

    /** Looks songs up in the background, so they start at once when their turn comes. */
    fun prefetch(songs: List<Song>) {
        for (s in songs) {
            if (links.containsKey(s.id) || running.containsKey(s.id)) continue
            pool.execute { runCatching { audioUrl(s) } }
        }
    }

    /** A song that wouldn't play: look it up from scratch next time (maybe another video). */
    fun forget(songId: String) {
        links.remove(songId)
        if (picked.remove(songId) != null) saveMatches()
    }

    /** The videos that match the song, best first: YouTube Music's songs and ordinary videos, searched at once. */
    private fun find(song: Song): List<String> {
        val yt = ServiceList.YouTube
        val query = "${song.artist} - ${Deezer.coreTitle(song.title)}"
        val searches = listOf(YoutubeSearchQueryHandlerFactory.MUSIC_SONGS, YoutubeSearchQueryHandlerFactory.VIDEOS).map { kind ->
            CompletableFuture.supplyAsync({
                runCatching {
                    SearchInfo.getInfo(yt, yt.searchQHFactory.fromQuery(query, listOf(kind), "")).relatedItems.filterIsInstance<StreamInfoItem>()
                        .take(10).map { Match.Result(it.url, it.name, it.uploaderName.orEmpty(), it.duration.toInt(), albumAudio = kind == YoutubeSearchQueryHandlerFactory.MUSIC_SONGS) }
                }.getOrDefault(emptyList())
            }, searchPool)
        }
        val ranked = Match.rank(song, searches.flatMap { runCatching { it.get() }.getOrDefault(emptyList()) })
        if (ranked.isEmpty()) throw IOException("Couldn't find “${song.title}” on YouTube.")
        return ranked.map { it.url }
    }

    /** Searches have their own threads, so a lookup waiting on them never blocks another's. */
    private val searchPool = Executors.newCachedThreadPool()
}
