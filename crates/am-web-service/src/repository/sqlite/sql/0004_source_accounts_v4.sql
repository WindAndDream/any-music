-- Any Music Web Service Schema v4: owner-scoped music source accounts and encrypted credentials

CREATE TABLE source_accounts (
    owner_id TEXT NOT NULL REFERENCES users(id),
    id TEXT NOT NULL CHECK (length(trim(id)) > 0),
    platform_id TEXT NOT NULL CHECK (platform_id IN ('bilibili', 'netease')),
    name TEXT NOT NULL CHECK (length(trim(name)) > 0),
    name_normalized TEXT NOT NULL CHECK (length(trim(name_normalized)) > 0),
    platform_user_id TEXT,
    platform_nickname TEXT,
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    authentication TEXT NOT NULL DEFAULT 'credential' CHECK (authentication IN ('credential', 'anonymous')),
    login_state TEXT NOT NULL DEFAULT 'signed-out' CHECK (login_state IN ('unknown', 'signed-in', 'signed-out')),
    verification_state TEXT NOT NULL DEFAULT 'not-required' CHECK (verification_state IN ('unknown', 'required', 'not-required')),
    connection_state TEXT NOT NULL DEFAULT 'unknown' CHECK (connection_state IN ('unknown', 'available', 'unavailable')),
    status TEXT NOT NULL DEFAULT 'signed-out' CHECK (length(trim(status)) > 0),
    user_agent TEXT NOT NULL DEFAULT '',
    pending INTEGER NOT NULL DEFAULT 0 CHECK (pending IN (0, 1)),
    created_at_ms INTEGER NOT NULL CHECK (created_at_ms >= 0),
    updated_at_ms INTEGER NOT NULL CHECK (updated_at_ms >= 0),
    PRIMARY KEY (owner_id, id),
    UNIQUE (owner_id, platform_id, name_normalized)
) STRICT;

CREATE UNIQUE INDEX idx_source_accounts_owner_platform_uid
    ON source_accounts (owner_id, platform_id, platform_user_id)
    WHERE platform_user_id IS NOT NULL;

CREATE INDEX idx_source_accounts_owner_platform
    ON source_accounts (owner_id, platform_id, created_at_ms, id);

CREATE TABLE source_account_credentials (
    owner_id TEXT NOT NULL,
    account_id TEXT NOT NULL,
    ciphertext BLOB NOT NULL CHECK (length(ciphertext) >= 28),
    updated_at_ms INTEGER NOT NULL CHECK (updated_at_ms >= 0),
    PRIMARY KEY (owner_id, account_id),
    FOREIGN KEY (owner_id, account_id) REFERENCES source_accounts(owner_id, id) ON DELETE CASCADE
) STRICT;
