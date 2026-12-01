-- Likes and playlists synced between your devices (Pulse 1.7 and Android 0.4).
-- Run once in Cloudflare: D1 -> pulse-accounts -> Console.
CREATE TABLE IF NOT EXISTS library (user_id INTEGER NOT NULL, key TEXT NOT NULL, value TEXT, at INTEGER NOT NULL, seq INTEGER NOT NULL, PRIMARY KEY (user_id, key));
CREATE INDEX IF NOT EXISTS library_seq ON library (user_id, seq);
