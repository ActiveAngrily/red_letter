-- Runtime overrides are separate from the versioned defaults shipped in releases.
CREATE TABLE admin_settings (
    key text PRIMARY KEY,
    value jsonb NOT NULL,
    updated_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE admin_feed_overrides (
    source_id text PRIMARY KEY,
    entry jsonb NOT NULL CHECK (jsonb_typeof(entry) = 'object'),
    enabled boolean NOT NULL DEFAULT true,
    updated_at timestamptz NOT NULL DEFAULT now()
);
-- Credentials are deliberately excluded from settings, history, and reader grants.
CREATE TABLE admin_secrets (
    key text PRIMARY KEY,
    value text NOT NULL,
    updated_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE admin_access_tokens (
    id text PRIMARY KEY,
    label text NOT NULL,
    role text NOT NULL CHECK (role IN ('viewer','editor','administrator')),
    digest text NOT NULL UNIQUE,
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL,
    revoked_at timestamptz
);
CREATE TABLE admin_audit (
    id bigserial PRIMARY KEY,
    occurred_at timestamptz NOT NULL DEFAULT now(),
    actor text NOT NULL,
    action text NOT NULL,
    target text NOT NULL,
    before_value jsonb,
    after_value jsonb
);
