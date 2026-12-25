-- Any Music Web Service Schema v1 baseline (historical reference & migration checksum anchor)
CREATE TABLE playlists (
    sequence INTEGER PRIMARY KEY,
    owner TEXT NOT NULL,
    id TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    description TEXT,
    created_at_ms INTEGER NOT NULL
) STRICT;

CREATE INDEX playlists_owner ON playlists (owner, sequence);
