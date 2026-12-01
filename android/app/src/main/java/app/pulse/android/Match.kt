package app.pulse.android

import kotlin.math.abs

/**
 * Which search result is the song: the same rules as the desktop app's `youtube::score`
 * (src/youtube.rs). Length first, then the song's own artist, then the title; covers,
 * reactions, sped-up edits and other versions nobody asked for are refused.
 */
object Match {
    /** A search result. `albumAudio`: from YouTube Music's songs (official album audio). */
    data class Result(val url: String, val title: String, val channel: String, val duration: Int, val albumAudio: Boolean = false)

    /** Lowercase letters and digits only; accents dropped and "$" read as "s" ("Ke$ha" = "Kesha"). */
    fun norm(s: String): String = java.text.Normalizer.normalize(s.lowercase().replace('$', 's'), java.text.Normalizer.Form.NFD)
        .filter { it.isLetterOrDigit() }

    /** " word word ": whole words, so " live " doesn't match "alive". */
    fun words(s: String) = " " + s.lowercase().map { if (it.isLetterOrDigit()) it else ' ' }.joinToString("").split(' ').filter { it.isNotEmpty() }.joinToString(" ") + " "

    private val UNWANTED = listOf(
        "live", "cover", "remix", "sped up", "slowed", "reverb", "nightcore", "8d", "karaoke", "instrumental", "1 hour", "loop",
        "tribute", "piano version", "acapella", "a cappella", "lofi", "bass boosted", "type beat", "parody", "reaction", "reacts",
        "reacting", "react", "mix", "rework", "extended", "made famous", "originally performed",
    )

    /** True if `candidate` is a version (cover, reaction, sped up…) that `wanted` doesn't ask for. */
    fun unwanted(wanted: String, candidate: String): Boolean {
        val (w, c) = words(wanted) to words(candidate)
        return UNWANTED.any { c.contains(" $it ") && !w.contains(" $it ") }
    }

    /** The title without "(feat. …)", "(Remastered)" or "- Radio Edit" extras, which YouTube's titles often leave out. */
    private fun gateTitle(title: String): String {
        var depth = 0
        val plain = StringBuilder()
        for (c in Deezer.coreTitle(title)) when {
            c == '(' || c == '[' -> depth++
            c == ')' || c == ']' -> depth = maxOf(depth - 1, 0)
            depth == 0 -> plain.append(c)
        }
        return norm(plain.toString().substringBefore(" - "))
    }

    /** Does a result's title name this song? The right length alone isn't enough: another song must not win. */
    fun titleMatches(songTitle: String, resultTitle: String): Boolean {
        val want = gateTitle(songTitle)
        if (want.isEmpty() || norm(resultTitle).contains(want)) return true
        // The short form of a longer title ("Song (Part 2)" -> "Song").
        val short = gateTitle(resultTitle)
        if (short.length >= 3 && want.contains(short) && short.length * 10 >= want.length * 7) return true
        // A spelling variant ("Fuckin" and "fuckn"): one small slip in a long enough title.
        if (want.length >= 8 && short.length >= 8 && editDistance(want, short) <= want.length / 8) return true
        // A censored title ("F***in"): what's left fits the song's title in order.
        if (resultTitle.contains('*') && short.length * 10 >= want.length * 6) {
            val rest = want.iterator()
            return short.all { c -> rest.asSequence().any { it == c } }
        }
        return false
    }

    private fun editDistance(a: String, b: String): Int {
        val row = IntArray(b.length + 1) { it }
        for (i in a.indices) {
            var diag = row[0]
            row[0] = i + 1
            for (j in b.indices) {
                val up = row[j + 1]
                row[j + 1] = minOf(diag + if (a[i] != b[j]) 1 else 0, up + 1, row[j] + 1)
                diag = up
            }
        }
        return row[b.length]
    }

    private fun isVideoVersion(t: String) = listOf("official video", "music video", "official mv", "(video)", "[video]", "visualizer", "visualiser", "official music video")
        .any { t.lowercase().contains(it) }

    /** Higher is better; below 0 it isn't the song. */
    fun score(song: Song, r: Result): Int {
        var s = 0
        val title = r.title.lowercase()
        val artist = norm(song.artist)
        fun byArtist(text: String): Boolean {
            val t = norm(text)
            return artist.isNotEmpty() && (t.contains(artist) || (t.length >= 4 && artist.contains(t)))
        }
        val topic = if (r.albumAudio) r.channel else r.channel.lowercase().removeSuffix(" - topic").takeIf { r.channel.lowercase().endsWith(" - topic") }
        if (r.duration > 0 && song.duration >= 60) {
            val diff = abs(r.duration - song.duration)
            s += when {
                diff <= 3 -> 40
                diff <= 8 -> 25
                diff <= 20 -> 5
                diff <= 45 -> -15
                else -> -40
            }
            if (r.duration < song.duration * 0.7) s -= 30 // a preview, a short or a cut
        }
        // Album audio is official, if it's this artist's. Another artist's album audio of the same title is a cover.
        if (topic != null) s += if (artist.isEmpty() || byArtist(topic)) 35 else -80
        if (artist.isNotEmpty()) {
            if (topic == null && byArtist(r.channel)) s += 20
            else if (byArtist(r.title)) s += 12
            else if (topic == null) s -= 25
        }
        val want = norm(Deezer.coreTitle(song.title))
        if (want.isNotEmpty() && norm(title).contains(want)) s += 25
        if (!titleMatches(song.title, r.title)) s -= 100
        if (title.contains("official audio") || (title.contains("audio") && !title.contains("video"))) s += 8
        if (isVideoVersion(title) && !isVideoVersion(song.title)) s -= 25
        val (t, c, mine) = Triple(words(r.title), words(r.channel), words(song.title))
        for (bad in UNWANTED) if (!mine.contains(" $bad ") && (t.contains(" $bad ") || c.contains(" $bad "))) s -= 150
        if (title.contains("lyrics") || title.contains("lyric video")) s -= 2
        return s
    }

    /** Results that look like the song, best first; music videos only when no audio version fits. */
    fun rank(song: Song, results: List<Result>): List<Result> = results.distinctBy { it.url }
        .map { it to score(song, it) }.filter { it.second >= 0 }
        .sortedWith(compareBy({ isVideoVersion(it.first.title) && !isVideoVersion(song.title) }, { -it.second }))
        .map { it.first }
}
