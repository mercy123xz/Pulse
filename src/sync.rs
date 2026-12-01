//! Likes and playlists, the same on every device signed in to your account (Pulse for
//! Android too). The server keeps one row per like ("like:<song id>") and per playlist
//! ("list:<its sync id>"), and the newest change of each wins, removals included
//! (server/worker.js, POST /me/library).
//!
//! Nothing here is hooked into the places that change the library: every few seconds the
//! library is compared with what the server last had (`State::known`), and what differs is sent.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::app::LocalPlaylist;
use crate::deezer::Track;

/// The server's limit per playlist; a bigger one stays on this PC only.
const MAX_SONGS: usize = 5000;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// The account this library last synced with ("" = none yet).
    pub user: String,
    /// The server's `next` from the last sync.
    pub since: u64,
    /// Each like or playlist as the server has it, as far as this PC knows: key -> fingerprint.
    pub known: HashMap<String, u64>,
    /// Changed here and not sent yet: key -> when it changed (ms).
    pub pending: HashMap<String, u64>,
}

/// One request's worth of changes, and what they were.
pub struct Outgoing {
    pub since: u64,
    pub changes: Vec<Value>,
    /// key -> (fingerprint sent, None for a removal; when it changed).
    pub sent: HashMap<String, (Option<u64>, u64)>,
}

/// Ids the server accepts (songs on your own computer never leave it).
pub fn valid_key(key: &str) -> bool {
    let rest = key.strip_prefix("like:").or_else(|| key.strip_prefix("list:"));
    rest.is_some_and(|r| (1..=150).contains(&r.len()) && r.chars().all(|c| c.is_ascii_alphanumeric() || "_:.-".contains(c)) && !r.starts_with("local:"))
}

pub fn like_key(t: &Track) -> String {
    format!("like:{}", t.id)
}

pub fn list_key(p: &LocalPlaylist) -> String {
    format!("list:{}", p.sync_id)
}

/// The library now: key -> fingerprint.
pub fn current(liked: &[Track], playlists: &[LocalPlaylist]) -> HashMap<String, u64> {
    let likes = liked.iter().map(|t| (like_key(t), 1));
    let lists = playlists.iter().filter(|p| !p.sync_id.is_empty()).map(|p| (list_key(p), p.fingerprint()));
    likes.chain(lists).filter(|(k, _)| valid_key(k)).collect()
}

/// Notes what changed here since the server last heard (`at`: now, in ms).
pub fn notice(state: &mut State, now: &HashMap<String, u64>, at: u64) {
    for (k, f) in now {
        if state.known.get(k) == Some(f) {
            state.pending.remove(k); // changed and changed back
        } else {
            state.pending.entry(k.clone()).or_insert(at);
        }
    }
    for k in state.known.keys().filter(|k| !now.contains_key(*k)) {
        state.pending.entry(k.clone()).or_insert(at);
    }
    let known = &state.known;
    state.pending.retain(|k, _| now.contains_key(k) || known.contains_key(k));
}

/// The next request: about a megabyte of changes at most.
pub fn outgoing(state: &mut State, liked: &[Track], added: &HashMap<String, u64>, playlists: &[LocalPlaylist], now: &HashMap<String, u64>) -> Outgoing {
    let mut out = Outgoing { since: state.since, changes: vec![], sent: HashMap::new() };
    let mut size = 0;
    let mut keys: Vec<(String, u64)> = state.pending.iter().map(|(k, a)| (k.clone(), *a)).collect();
    keys.sort_by_key(|(_, a)| *a);
    for (key, at) in keys {
        let value = if let Some(id) = key.strip_prefix("like:") {
            liked.iter().find(|t| t.id == id).map(|t| json!({ "song": t, "added": added.get(id).copied().unwrap_or(0) }))
        } else {
            let id = &key[5..];
            match playlists.iter().find(|p| p.sync_id == id) {
                Some(p) => {
                    let songs = crate::account::shareable(&p.tracks);
                    if songs.len() > MAX_SONGS {
                        state.pending.remove(&key);
                        continue;
                    }
                    Some(json!({ "name": p.name, "tracks": songs }))
                }
                None => None,
            }
        };
        let bytes = value.as_ref().map_or(4, |v| v.to_string().len());
        if size > 0 && size + bytes > 1_000_000 {
            break;
        }
        size += bytes;
        out.sent.insert(key.clone(), (value.as_ref().and_then(|_| now.get(&key).copied()), at));
        out.changes.push(json!({ "key": key, "at": at, "value": value }));
    }
    out
}

/// After the server said yes: what was sent is what it has now (unless it changed again meanwhile).
/// Returns the server's rows to apply here: not the ones just sent, nor ones changed here since.
pub fn received(state: &mut State, sent: &HashMap<String, (Option<u64>, u64)>, reply: &Value) -> Vec<(String, Option<Value>)> {
    for (key, (fp, at)) in sent {
        match fp {
            Some(f) => state.known.insert(key.clone(), *f),
            None => state.known.remove(key),
        };
        if state.pending.get(key) == Some(at) {
            state.pending.remove(key);
        }
    }
    if let Some(next) = reply.get("next").and_then(Value::as_u64) {
        state.since = next;
    }
    let rows = reply.get("changes").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut seen = HashSet::new();
    rows.into_iter()
        .rev() // oldest first from the server; the last of a key is its newest
        .filter_map(|r| {
            let key = r.get("key")?.as_str()?.to_string();
            let value = r.get("value").filter(|v| !v.is_null()).cloned();
            (valid_key(&key) && !sent.contains_key(&key) && !state.pending.contains_key(&key) && seen.insert(key.clone())).then_some((key, value))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: &str) -> Track {
        Track { id: id.into(), title: format!("Song {id}"), ..Default::default() }
    }

    fn list(id: &str, songs: &[&str]) -> LocalPlaylist {
        LocalPlaylist { name: "Gym".into(), sync_id: id.into(), tracks: songs.iter().map(|s| song(s)).collect(), ..Default::default() }
    }

    #[test]
    fn keys_the_server_accepts() {
        assert!(valid_key("like:dz:123"));
        assert!(valid_key("list:3f2a-b"));
        assert!(!valid_key("like:local:C:\\Music\\a.mp3"));
        assert!(!valid_key("like:imp:shared:été"));
        assert!(!valid_key("secret:1"));
    }

    #[test]
    fn changes_go_up_once_and_removals_too() {
        let mut s = State::default();
        let (liked, lists) = (vec![song("dz:1")], vec![list("a", &["dz:2"])]);
        let now = current(&liked, &lists);
        notice(&mut s, &now, 10);
        let out = outgoing(&mut s, &liked, &HashMap::new(), &lists, &now);
        assert_eq!(out.changes.len(), 2);
        let back = received(&mut s, &out.sent, &json!({ "next": 5, "changes": [{ "key": "like:dz:1", "value": {} }, { "key": "like:dz:9", "value": { "song": {} } }] }));
        assert!(s.pending.is_empty() && s.since == 5);
        assert_eq!(back.len(), 1, "only what came from elsewhere is applied: {back:?}");
        // Nothing changed: nothing to send.
        notice(&mut s, &current(&liked, &lists), 20);
        assert!(s.pending.is_empty());
        // Unliked and the playlist deleted: both go up as removals.
        let now = current(&[], &[]);
        notice(&mut s, &now, 30);
        let out = outgoing(&mut s, &[], &HashMap::new(), &[], &now);
        assert!(out.changes.iter().all(|c| c["value"].is_null()) && out.changes.len() == 2);
        received(&mut s, &out.sent, &json!({ "next": 6, "changes": [] }));
        assert!(s.known.is_empty() && s.pending.is_empty());
    }

    #[test]
    fn a_change_made_while_sending_is_kept_and_wins() {
        let mut s = State::default();
        let lists = vec![list("a", &["dz:2"])];
        let now = current(&[], &lists);
        notice(&mut s, &now, 10);
        let out = outgoing(&mut s, &[], &HashMap::new(), &lists, &now);
        // Edited again before the reply came: still pending, and another device's version isn't applied over it.
        s.pending.insert("list:a".into(), 11);
        let back = received(&mut s, &out.sent, &json!({ "changes": [{ "key": "list:a", "value": { "name": "Other" } }] }));
        assert!(back.is_empty() && s.pending.contains_key("list:a"));
    }
}
