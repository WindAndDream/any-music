-- Any Music Web Service Schema v3: bounded owner-scoped playlist cover storage

CREATE TABLE playlist_covers (
    owner_id TEXT NOT NULL REFERENCES users(id),
    cover_id TEXT NOT NULL CHECK (cover_id LIKE 'playlist-cover:%' AND length(cover_id) = 51),
    mime_type TEXT NOT NULL CHECK (mime_type IN ('image/jpeg', 'image/png', 'image/webp')),
    size_bytes INTEGER NOT NULL CHECK (size_bytes > 0 AND size_bytes <= 524288),
    sha256 TEXT NOT NULL CHECK (length(sha256) = 64),
    data BLOB NOT NULL,
    created_at_ms INTEGER NOT NULL CHECK (created_at_ms >= 0),
    PRIMARY KEY (owner_id, cover_id)
) STRICT;

CREATE INDEX idx_playlist_covers_owner_created
    ON playlist_covers (owner_id, created_at_ms DESC);
