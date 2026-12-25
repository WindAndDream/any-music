-- Any Music Web Service Schema v2: server-authoritative library and scoped namespaces

CREATE TABLE schema_migrations (
    version INTEGER PRIMARY KEY,
    name TEXT NOT NULL CHECK (length(trim(name)) > 0),
    checksum TEXT NOT NULL CHECK (length(trim(checksum)) > 0),
    applied_at_ms INTEGER NOT NULL CHECK (applied_at_ms >= 0)
) STRICT;

CREATE TABLE users (
    id TEXT PRIMARY KEY CHECK (length(trim(id)) > 0),
    display_name TEXT NOT NULL DEFAULT '',
    library_revision INTEGER NOT NULL DEFAULT 1 CHECK (library_revision >= 1),
    history_limit INTEGER NOT NULL DEFAULT 500 CHECK (history_limit BETWEEN 1 AND 500),
    created_at_ms INTEGER NOT NULL CHECK (created_at_ms >= 0),
    updated_at_ms INTEGER NOT NULL CHECK (updated_at_ms >= 0),
    deleted_at_ms INTEGER CHECK (deleted_at_ms IS NULL OR deleted_at_ms >= 0)
) STRICT;

CREATE TABLE user_identity_bindings (
    issuer TEXT NOT NULL CHECK (length(trim(issuer)) > 0),
    subject TEXT NOT NULL CHECK (length(trim(subject)) > 0),
    user_id TEXT NOT NULL REFERENCES users(id),
    permissions_json TEXT NOT NULL DEFAULT '[]',
    revoked_at_ms INTEGER CHECK (revoked_at_ms IS NULL OR revoked_at_ms >= 0),
    created_at_ms INTEGER NOT NULL CHECK (created_at_ms >= 0),
    PRIMARY KEY (issuer, subject)
) STRICT;

CREATE INDEX idx_user_identity_bindings_user
    ON user_identity_bindings (user_id);

CREATE TABLE tracks (
    owner_id TEXT NOT NULL REFERENCES users(id),
    track_id TEXT NOT NULL CHECK (length(trim(track_id)) > 0),
    plugin_id TEXT NOT NULL CHECK (length(trim(plugin_id)) > 0),
    media_kind TEXT NOT NULL CHECK (media_kind IN ('video', 'audio', 'custom')),
    resource_id TEXT NOT NULL,
    part_id TEXT,
    page_url TEXT,
    title TEXT NOT NULL,
    custom_name TEXT,
    artwork_url TEXT,
    duration_ms INTEGER CHECK (duration_ms IS NULL OR duration_ms >= 0),
    source_duration_ms INTEGER CHECK (source_duration_ms IS NULL OR source_duration_ms >= 0),
    published_at_ms INTEGER,
    description TEXT,
    artists_json TEXT NOT NULL DEFAULT '[]',
    source_tags_json TEXT NOT NULL DEFAULT '[]',
    statistics_json TEXT,
    acquisition_json TEXT,
    favorited_at_ms INTEGER CHECK (favorited_at_ms IS NULL OR favorited_at_ms >= 0),
    added_at_ms INTEGER NOT NULL CHECK (added_at_ms >= 0),
    updated_at_ms INTEGER NOT NULL CHECK (updated_at_ms >= 0),
    PRIMARY KEY (owner_id, track_id)
) STRICT;

CREATE INDEX idx_tracks_owner_fav
    ON tracks (owner_id, favorited_at_ms DESC)
    WHERE favorited_at_ms IS NOT NULL;

CREATE INDEX idx_tracks_owner_updated
    ON tracks (owner_id, updated_at_ms DESC);

CREATE TABLE playlists (
    owner_id TEXT NOT NULL REFERENCES users(id),
    id TEXT NOT NULL CHECK (length(trim(id)) > 0),
    sort_order INTEGER NOT NULL CHECK (sort_order >= 0),
    name TEXT NOT NULL CHECK (length(trim(name)) > 0),
    name_normalized TEXT NOT NULL CHECK (length(trim(name_normalized)) > 0),
    description TEXT,
    cover_ref TEXT,
    revision INTEGER NOT NULL DEFAULT 1 CHECK (revision >= 1),
    created_at_ms INTEGER NOT NULL CHECK (created_at_ms >= 0),
    updated_at_ms INTEGER NOT NULL CHECK (updated_at_ms >= 0),
    PRIMARY KEY (owner_id, id),
    UNIQUE (owner_id, name_normalized)
) STRICT;

CREATE INDEX idx_playlists_owner_order
    ON playlists (owner_id, sort_order, created_at_ms, id);

CREATE TABLE playlist_tracks (
    owner_id TEXT NOT NULL,
    playlist_id TEXT NOT NULL,
    track_id TEXT NOT NULL,
    position INTEGER NOT NULL CHECK (position >= 0),
    added_at_ms INTEGER NOT NULL CHECK (added_at_ms >= 0),
    PRIMARY KEY (owner_id, playlist_id, track_id),
    FOREIGN KEY (owner_id, playlist_id) REFERENCES playlists(owner_id, id) ON DELETE CASCADE,
    FOREIGN KEY (owner_id, track_id) REFERENCES tracks(owner_id, track_id) ON DELETE CASCADE
) STRICT;

CREATE INDEX idx_playlist_tracks_order
    ON playlist_tracks (owner_id, playlist_id, position);

CREATE TABLE custom_tracks (
    owner_id TEXT NOT NULL,
    track_id TEXT NOT NULL,
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    recipe_json TEXT NOT NULL,
    creator_json TEXT,
    source_credits_json TEXT NOT NULL DEFAULT '[]',
    created_at_ms INTEGER NOT NULL CHECK (created_at_ms >= 0),
    PRIMARY KEY (owner_id, track_id),
    FOREIGN KEY (owner_id, track_id) REFERENCES tracks(owner_id, track_id) ON DELETE CASCADE
) STRICT;

CREATE TABLE playback_history (
    owner_id TEXT NOT NULL,
    track_id TEXT NOT NULL,
    entry_id TEXT NOT NULL CHECK (length(trim(entry_id)) > 0),
    started_at_ms INTEGER NOT NULL CHECK (started_at_ms >= 0),
    updated_at_ms INTEGER NOT NULL CHECK (updated_at_ms >= 0),
    position_ms INTEGER NOT NULL DEFAULT 0 CHECK (position_ms >= 0),
    duration_ms INTEGER CHECK (duration_ms IS NULL OR duration_ms >= 0),
    completed INTEGER NOT NULL DEFAULT 0 CHECK (completed IN (0, 1)),
    completed_at_ms INTEGER CHECK (completed_at_ms IS NULL OR completed_at_ms >= 0),
    play_count INTEGER NOT NULL DEFAULT 1 CHECK (play_count >= 1),
    custom_track_version INTEGER CHECK (custom_track_version IS NULL OR custom_track_version >= 1),
    PRIMARY KEY (owner_id, track_id),
    FOREIGN KEY (owner_id, track_id) REFERENCES tracks(owner_id, track_id) ON DELETE CASCADE
) STRICT;

CREATE INDEX idx_history_owner_recent
    ON playback_history (owner_id, updated_at_ms DESC);

CREATE TABLE user_kv_namespaces (
    owner_id TEXT NOT NULL REFERENCES users(id),
    namespace TEXT NOT NULL CHECK (length(trim(namespace)) > 0),
    key TEXT NOT NULL CHECK (length(trim(key)) > 0),
    value_json TEXT NOT NULL,
    revision INTEGER NOT NULL DEFAULT 1 CHECK (revision >= 1),
    updated_at_ms INTEGER NOT NULL CHECK (updated_at_ms >= 0),
    PRIMARY KEY (owner_id, namespace, key)
) STRICT;
