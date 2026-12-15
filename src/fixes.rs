//! Song fixes: a short list on Pulse's server of songs the catalog gets wrong. Deezer
//! lists some songs only as a 30-second clip ("Firework" by Katy Perry, in the US); the
//! list has their real length, so Pulse shows 3:47 instead of 0:30. A fix can also name
//! the YouTube video to play for a song that keeps finding the wrong one.
//!
//! Fixes are added by hand in Cloudflare (see server/README.md). The app only reads them,
//! once per song per session, and only for songs that need one (a clip-length song, or
//! the song about to play).

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use crate::deezer::{AlbumInfo, ArtistRef, Track};

#[derive(Debug, Clone, Default, PartialEq, serde::Deserialize)]
#[serde(default)]
pub struct Fix {
    /// The song's real length in seconds (0: no change).
    pub duration: u32,
    /// The YouTube video to play ("" or none: search as usual).
    pub video: Option<String>,
}

/// What's known per song id: a fix, or None for "asked, there's none".
/// Videos picked by hand with "Choose version" (song id → video id). Like a song fix, they're
/// played as they are, without searching or checking the title.
static MINE: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);

/// Loads the hand-picked videos from the library at start.
pub fn set_mine(picked: HashMap<String, String>) {
    *MINE.lock().unwrap() = picked;
}

/// Picks a video for a song (`None` goes back to Pulse finding it).
pub fn choose(id: &str, video: Option<&str>) {
    let mut mine = MINE.lock().unwrap();
    match video {
        Some(v) => mine.insert(id.to_string(), v.to_string()),
        None => mine.remove(id),
    };
}

static KNOWN: LazyLock<Mutex<HashMap<String, Option<Fix>>>> = LazyLock::new(Default::default);

/// Lengths learned by playing a song (its audio is the real length).
static PLAYED: LazyLock<Mutex<HashMap<String, u32>>> = LazyLock::new(Default::default);

/// A Deezer length this short is the clip, not the song.
pub fn is_clip(t: &Track) -> bool {
    t.id.starts_with("dz:") && t.duration <= 30
}

/// Asks the server about the songs not asked about yet. Errors are left for next time.
pub fn lookup(ids: &[String]) {
    let missing: Vec<String> = {
        let known = KNOWN.lock().unwrap();
        let mut m: Vec<String> = ids.iter().filter(|id| !known.contains_key(*id)).cloned().collect();
        m.sort();
        m.dedup();
        m
    };
    if missing.is_empty() || cfg!(test) {
        return;
    }
    for chunk in missing.chunks(100) {
        if let Ok(found) = crate::account::song_fixes(chunk) {
            let mut known = KNOWN.lock().unwrap();
            for id in chunk {
                known.insert(id.clone(), found.get(id).cloned());
            }
        }
    }
}

/// Fixes the lengths of songs Deezer lists as a clip (fetched songs, before they're shown).
/// Without a fix the length is left blank (0) rather than a wrong 0:30.
pub fn apply(tracks: &mut [Track]) {
    let ids: Vec<String> = tracks.iter().filter(|t| is_clip(t)).map(|t| t.id.clone()).collect();
    if ids.is_empty() {
        return;
    }
    lookup(&ids);
    for t in tracks.iter_mut().filter(|t| is_clip(t)) {
        t.duration = known_length(&t.id).unwrap_or(0);
    }
}

fn known_length(id: &str) -> Option<u32> {
    if let Some(&s) = PLAYED.lock().unwrap().get(id) {
        return Some(s);
    }
    KNOWN.lock().unwrap().get(id).cloned().flatten().map(|f| f.duration).filter(|&d| d > 0)
}

/// The length to show for a song: its own, or for a clip-length song the real one if it's
/// known (else 0: shown blank). Never asks the server, so it's fine to call while drawing.
pub fn shown_length(t: &Track) -> u32 {
    if is_clip(t) { known_length(&t.id).unwrap_or(0) } else { t.duration }
}

/// Remembers a song's real length once its audio is open.
pub fn played(id: &str, secs: u32) {
    PLAYED.lock().unwrap().insert(id.to_string(), secs);
}

/// The video a fix names for this song, if any.
pub fn video(id: &str) -> Option<String> {
    if let Some(v) = MINE.lock().unwrap().get(id) {
        return Some(v.clone());
    }
    lookup(&[id.to_string()]);
    KNOWN.lock().unwrap().get(id).cloned().flatten().and_then(|f| f.video).filter(|v| !v.trim().is_empty())
}

/// Songs and releases moved by hand: added to one artist page and hidden from another in
/// the server's artist fixes. Deezer files some artists' releases under a pile of
/// namesakes (the real Yumi's TRASH sits under 137 releases by other Yumis); a move credits
/// them to the real artist, so song links and search open that page.
/// "album:<n>" / "track:<n>" → (from artist, to artist), when it was asked, and whether it
/// was fetched (a failure is asked again sooner).
type Moves = HashMap<String, (String, String)>;
static MOVES: LazyLock<Mutex<Option<(Instant, bool, Moves)>>> = LazyLock::new(Default::default);

/// The moves, fetched once per half hour (two minutes after a failure). Blocks only the
/// first caller; Deezer requests run on worker threads.
fn moves() -> Moves {
    let mut m = MOVES.lock().unwrap();
    let stale = match m.as_ref() {
        None => true,
        Some((at, ok, _)) => at.elapsed() > Duration::from_secs(if *ok { 1800 } else { 120 }),
    };
    if stale && !cfg!(test) {
        *m = Some(match crate::account::artist_moves() {
            Ok(v) => (Instant::now(), true, v),
            Err(_) => (Instant::now(), false, m.take().map(|(_, _, v)| v).unwrap_or_default()),
        });
    }
    m.as_ref().map(|(_, _, v)| v.clone()).unwrap_or_default()
}

fn credit(artists: &mut [&mut ArtistRef], (from, to): &(String, String)) {
    for a in artists.iter_mut().filter(|a| a.id == *from) {
        a.id = to.clone();
        // The pile's picture (usually none); the artist page has the real one.
        a.picture = None;
    }
}

/// Credits a moved song to the artist it was moved to.
pub fn move_track(t: &mut Track) {
    let Some(n) = t.id.strip_prefix("dz:") else { return };
    let moves = moves();
    let keys = [Some(format!("track:{n}")), t.album.as_ref().map(|a| format!("album:{}", a.id))];
    for mv in keys.iter().flatten().filter_map(|k| moves.get(k)) {
        let mut artists: Vec<&mut ArtistRef> = std::iter::once(&mut t.artist).chain(t.featured.iter_mut()).collect();
        credit(&mut artists, mv);
    }
}

/// Credits a moved release to the artist it was moved to.
pub fn move_album(a: &mut AlbumInfo) {
    if let Some(mv) = moves().get(&format!("album:{}", a.id)) {
        credit(&mut [&mut a.artist], mv);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moved_songs_and_releases_credit_the_real_artist() {
        let mv = |from: &str, to: &str| (from.to_string(), to.to_string());
        *MOVES.lock().unwrap() = Some((Instant::now(), true, HashMap::from([("album:10".into(), mv("498063", "300085001")), ("track:7".into(), mv("498063", "300085001"))])));
        let pile = ArtistRef { id: "498063".into(), name: "Yumi".into(), picture: Some("none.jpg".into()) };
        let other = ArtistRef { id: "1".into(), name: "Softwilly".into(), picture: None };
        // On a moved release: the pile becomes the real artist, others stay.
        let mut t = Track { id: "dz:5".into(), artist: other.clone(), featured: vec![pile.clone()], album: Some(crate::deezer::AlbumRef { id: "10".into(), title: "Partyy".into() }), ..Default::default() };
        move_track(&mut t);
        assert_eq!((t.artist.id.as_str(), t.featured[0].id.as_str(), t.featured[0].picture.as_deref()), ("1", "300085001", None));
        // A moved song on another release.
        let mut t = Track { id: "dz:7".into(), artist: pile.clone(), ..Default::default() };
        move_track(&mut t);
        assert_eq!(t.artist.id, "300085001");
        // Not moved: left alone.
        let mut t = Track { id: "dz:8".into(), artist: pile.clone(), album: Some(crate::deezer::AlbumRef { id: "11".into(), title: "Still".into() }), ..Default::default() };
        move_track(&mut t);
        assert_eq!(t.artist.id, "498063");
        let mut a = AlbumInfo { id: "10".into(), artist: pile.clone(), ..Default::default() };
        move_album(&mut a);
        assert_eq!(a.artist.id, "300085001");
        *MOVES.lock().unwrap() = None;
    }

    #[test]
    fn a_chosen_video_wins_and_can_be_undone() {
        choose("imp:test:chosen", Some("abcdefghijk"));
        assert_eq!(video("imp:test:chosen").as_deref(), Some("abcdefghijk"));
        choose("imp:test:chosen", None);
        assert_eq!(video("imp:test:chosen"), None);
    }

    #[test]
    fn clip_lengths_are_blank_until_known() {
        let mut t = vec![Track { id: "dz:1".into(), duration: 30, ..Default::default() }, Track { id: "dz:2".into(), duration: 227, ..Default::default() }];
        assert_eq!(shown_length(&t[0]), 0);
        KNOWN.lock().unwrap().insert("dz:1".into(), Some(Fix { duration: 227, video: None }));
        apply(&mut t);
        assert_eq!((t[0].duration, t[1].duration), (227, 227));
        let clip = Track { id: "dz:3".into(), duration: 30, ..Default::default() };
        played("dz:3", 240);
        assert_eq!(shown_length(&clip), 240);
    }
}
