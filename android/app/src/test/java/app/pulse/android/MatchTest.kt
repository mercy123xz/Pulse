package app.pulse.android

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The same cases as the desktop app's matching tests (src/youtube.rs). */
class MatchTest {
    private val song = Song("1", "Wen We Fuckin", "deathtoricky", "", null, 150)

    @Test fun spellingVariantsAndCensoredTitlesMatch() {
        assertTrue(Match.titleMatches("Wen We Fuckin", "wen we fuckn"))
        assertTrue(Match.titleMatches("Wen We Fuckin", "Wen We F***in (Official Audio)"))
        assertTrue(Match.titleMatches("Enter Sandman (Remastered 2021)", "Enter Sandman"))
    }

    @Test fun anotherSongIsRefused() {
        assertFalse(Match.titleMatches("Wen We Fuckin", "KD! - Back2TheBasics"))
        assertTrue(Match.unwanted("Wen We Fuckin", "Wen We Fuckin (REACTION)"))
        assertFalse(Match.unwanted("Live Forever", "Live Forever"))
    }

    @Test fun albumAudioBeatsVideosReactionsAndOtherSongs() {
        val ranked = Match.rank(song, listOf(
            Match.Result("a", "Back2TheBasics", "KD!", 150),
            Match.Result("b", "Wen We Fuckin (Official Music Video)", "deathtoricky", 190),
            Match.Result("c", "reacting to Wen We Fuckin", "someone", 150),
            Match.Result("d", "Wen We Fuckin", "deathtoricky", 151, albumAudio = true),
        ))
        assertEquals(listOf("d", "b"), ranked.map { it.url })
    }
}
