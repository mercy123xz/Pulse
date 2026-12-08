//! Custom songs: a YouTube or SoundCloud link the person pastes in (an unreleased song,
//! say). The song's id holds the link, so it plays, saves, downloads and shares without
//! any search or Deezer lookup, and it is never second-guessed like a catalog song.
//!
//! Ids: `custom:yt:<video id>` and `custom:sc:<soundcloud address>`.

use crate::deezer::{ArtistRef, Track};
use serde::Deserialize;
use std::time::Duration;

pub const PREFIX: &str = "custom:";
const SC_HOME: &str = "https://soundcloud.com/";

pub fn is_custom(id: &str) -> bool {
    id.starts_with(PREFIX)
}

#[derive(Debug, Clone, PartialEq)]
pub enum Link {
    YouTube(String),
    SoundCloud(String),
}

/// Reads a pasted link: one YouTube video or one SoundCloud track.
pub fn parse(text: &str) -> Result<Link, String> {
    let text = text.trim();
    if let Some(id) = crate::youtube::video_id_in_link(text) {
        return Ok(Link::YouTube(id));
    }
    let lower = text.to_lowercase();
    let path = ["https://", "http://"]
        .iter()
        .find_map(|p| lower.strip_prefix(p))
        .map(|r| r.strip_prefix("www.").or_else(|| r.strip_prefix("m.")).unwrap_or(r))
        .and_then(|r| r.strip_prefix("soundcloud.com/"));
    if let Some(path) = path {
        // Keep the original letters (SoundCloud addresses are case-insensitive, but be safe).
        let path = text.get(text.len().saturating_sub(path.len())..).unwrap_or(path);
        let path = path.split(['?', '#']).next().unwrap_or("").trim_end_matches('/');
        let parts: Vec<&str> = path.split('/').collect();
        if parts.get(1) == Some(&"sets") || parts.iter().any(|p| p.is_empty()) {
            return Err("That's a playlist or a profile. Paste a link to one song.".into());
        }
        if parts.len() == 2 || (parts.len() == 3 && parts[2].starts_with("s-")) {
            return Ok(Link::SoundCloud(format!("{SC_HOME}{path}")));
        }
        return Err("That SoundCloud link isn't a single song.".into());
    }
    Err("Paste a link to a YouTube video or a SoundCloud song.".into())
}

/// The id Pulse saves for a custom song.
pub fn id_for(link: &Link) -> String {
    match link {
        Link::YouTube(v) => format!("{PREFIX}yt:{v}"),
        Link::SoundCloud(u) => format!("{PREFIX}sc:{u}"),
    }
}

/// What Pulse plays for a custom song, in the form the player already knows: a YouTube
/// video id, or `sc:<address>`.
pub fn video_of(id: &str) -> Option<String> {
    let rest = id.strip_prefix(PREFIX)?;
    if let Some(v) = rest.strip_prefix("yt:") {
        let ok = v.len() == 11 && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        return ok.then(|| v.to_string());
    }
    let sc = format!("sc:{}", rest.strip_prefix("sc:")?);
    crate::soundcloud::url_of(&sc).is_some().then_some(sc)
}

/// The link to open in a browser.
pub fn url_of(id: &str) -> Option<String> {
    match video_of(id)? {
        v if v.starts_with("sc:") => Some(v[3..].to_string()),
        v => Some(format!("https://www.youtube.com/watch?v={v}")),
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Info {
    title: String,
    track: Option<String>,
    artist: Option<String>,
    creator: Option<String>,
    uploader: Option<String>,
    channel: Option<String>,
    duration: Option<f64>,
    thumbnail: Option<String>,
}

/// Reads yt-dlp's description of the link into a song.
pub fn track_from(link: &Link, json: &str) -> Result<Track, String> {
    let info: Info = serde_json::from_str(json).map_err(|e| format!("Unexpected reply for that link ({e})"))?;
    let clean = |s: &Option<String>| s.as_deref().map(|s| s.trim().trim_end_matches(" - Topic").trim().to_string()).filter(|s| !s.is_empty());
    let named_artist = clean(&info.artist).map(|a| a.split(',').next().unwrap_or("").trim().to_string()).or_else(|| clean(&info.creator));
    let mut title = clean(&info.track).unwrap_or_else(|| info.title.trim().to_string());
    let mut artist = named_artist.clone();
    // "Artist - Song" is how most uploads are named when the site doesn't say who made it.
    if artist.is_none()
        && let Some((a, b)) = title.split_once(" - ")
        && !a.trim().is_empty()
        && !b.trim().is_empty()
    {
        artist = Some(a.trim().to_string());
        title = b.trim().to_string();
    }
    if title.is_empty() {
        return Err("That link has no title. Is it a public song?".into());
    }
    let artist = artist.or_else(|| clean(&info.uploader)).or_else(|| clean(&info.channel)).unwrap_or_else(|| "Unknown artist".into());
    let cover = match link {
        Link::YouTube(v) => Some(format!("https://i.ytimg.com/vi/{v}/hqdefault.jpg")),
        Link::SoundCloud(_) => info.thumbnail.clone().map(|t| t.replace("-original.", "-t500x500.")),
    };
    Ok(Track {
        id: id_for(link),
        title,
        duration: info.duration.filter(|d| d.is_finite() && *d > 0.0).map(|d| d as u32).unwrap_or(0),
        artist: ArtistRef { id: String::new(), name: artist, picture: None },
        cover_small: cover.clone(),
        cover_big: cover,
        ..Default::default()
    })
}

/// Asks yt-dlp what the link is (title, uploader, length, picture). Takes a few seconds.
pub fn fetch(link: &Link) -> Result<Track, String> {
    let tools = crate::youtube::ensure_tools(&|_| {})?;
    let url = match link {
        Link::YouTube(v) => format!("https://www.youtube.com/watch?v={v}"),
        Link::SoundCloud(u) => u.clone(),
    };
    let mut args = crate::youtube::base_args(&tools);
    args.extend(["--no-playlist".into(), "--skip-download".into(), "-J".into(), url]);
    let json = crate::youtube::run(&tools.ytdlp, &args, Duration::from_secs(40)).map_err(|e| {
        crate::audio::trace(&format!("custom: {e}"));
        if e.starts_with("Couldn't reach") { e } else { "Couldn't read that link. Is it a public song?".to_string() }
    })?;
    track_from(link, &json)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_youtube_and_soundcloud_links() {
        assert_eq!(parse("https://youtu.be/LGzannHdxxU?t=3"), Ok(Link::YouTube("LGzannHdxxU".into())));
        assert_eq!(parse(" https://www.youtube.com/watch?v=LGzannHdxxU&list=PL1 "), Ok(Link::YouTube("LGzannHdxxU".into())));
        assert_eq!(parse("https://soundcloud.com/Some-Artist/Cool-Song?si=abc"), Ok(Link::SoundCloud("https://soundcloud.com/Some-Artist/Cool-Song".into())));
        assert_eq!(parse("https://www.soundcloud.com/a/b/s-Xyz123"), Ok(Link::SoundCloud("https://soundcloud.com/a/b/s-Xyz123".into())));
        assert!(parse("https://soundcloud.com/a/sets/mix").is_err(), "playlists are refused");
        assert!(parse("https://soundcloud.com/a").is_err(), "profiles are refused");
        assert!(parse("https://open.spotify.com/track/abc").is_err());
        assert!(parse("some song").is_err());
    }

    #[test]
    fn ids_hold_what_the_player_needs() {
        let yt = id_for(&Link::YouTube("LGzannHdxxU".into()));
        assert_eq!(yt, "custom:yt:LGzannHdxxU");
        assert_eq!(video_of(&yt).as_deref(), Some("LGzannHdxxU"));
        assert_eq!(url_of(&yt).as_deref(), Some("https://www.youtube.com/watch?v=LGzannHdxxU"));
        let sc = id_for(&Link::SoundCloud("https://soundcloud.com/a/b".into()));
        assert_eq!(video_of(&sc).as_deref(), Some("sc:https://soundcloud.com/a/b"));
        assert_eq!(url_of(&sc).as_deref(), Some("https://soundcloud.com/a/b"));
        assert_eq!(video_of("custom:sc:https://evil.example/a"), None);
        assert_eq!(video_of("custom:yt:short"), None);
        assert_eq!(video_of("dz:123"), None);
        assert!(is_custom(&yt) && !is_custom("dz:1"));
    }

    #[test]
    fn builds_a_song_from_yt_dlps_answer() {
        let l = Link::YouTube("LGzannHdxxU".into());
        let t = track_from(&l, r#"{"title":"Some Band - Unreleased Song","uploader":"Fan Channel","duration":187.4}"#).unwrap();
        assert_eq!((t.title.as_str(), t.artist.name.as_str(), t.duration), ("Unreleased Song", "Some Band", 187));
        assert_eq!(t.cover_big.as_deref(), Some("https://i.ytimg.com/vi/LGzannHdxxU/hqdefault.jpg"));
        let t = track_from(&l, r#"{"title":"Plain Title","track":"Real Name","artist":"A, B","uploader":"x"}"#).unwrap();
        assert_eq!((t.title.as_str(), t.artist.name.as_str()), ("Real Name", "A"));
        let t = track_from(&l, r#"{"title":"Just a title","channel":"Band - Topic"}"#).unwrap();
        assert_eq!(t.artist.name, "Band");
        let sc = Link::SoundCloud("https://soundcloud.com/a/b".into());
        let t = track_from(&sc, r#"{"title":"Demo","uploader":"someone","thumbnail":"https://i1.sndcdn.com/artworks-x-original.jpg"}"#).unwrap();
        assert_eq!(t.cover_small.as_deref(), Some("https://i1.sndcdn.com/artworks-x-t500x500.jpg"));
        assert!(track_from(&l, r#"{"title":"  "}"#).is_err());
        assert!(track_from(&l, "not json").is_err());
    }
}
