-- Private, immutable source versions and independently licensed image provenance.
CREATE TABLE source_snapshots (
    id text PRIMARY KEY,
    report_id text NOT NULL REFERENCES feed_reports(id),
    source_id text NOT NULL,
    publisher text NOT NULL,
    requested_url text NOT NULL,
    canonical_url text NOT NULL,
    fetched_url text NOT NULL,
    title text NOT NULL,
    author text,
    language text,
    published_at timestamptz,
    modified_at timestamptz,
    fetched_at timestamptz NOT NULL DEFAULT now(),
    last_verified_at timestamptz NOT NULL DEFAULT now(),
    images_discovered boolean NOT NULL DEFAULT true,
    retrieval_method text NOT NULL,
    extraction_version text NOT NULL,
    http_metadata jsonb NOT NULL DEFAULT '{}'::jsonb,
    blocks jsonb NOT NULL CHECK (jsonb_typeof(blocks) = 'array'),
    body_hash text NOT NULL,
    version_hash text NOT NULL,
    report_metadata_hash text NOT NULL,
    policy_version text NOT NULL,
    body_model_allowed boolean NOT NULL,
    article_evidence_allowed boolean NOT NULL,
    completeness text NOT NULL CHECK (completeness = 'complete'),
    UNIQUE (report_id, version_hash)
);
CREATE INDEX source_snapshots_recent ON source_snapshots (report_id, fetched_at DESC);

CREATE TABLE media_assets (
    id text PRIMARY KEY,
    original_hash text NOT NULL UNIQUE,
    content_hash text NOT NULL UNIQUE,
    object_key text NOT NULL UNIQUE,
    media_type text NOT NULL,
    width integer NOT NULL CHECK (width > 0),
    height integer NOT NULL CHECK (height > 0),
    byte_size bigint NOT NULL CHECK (byte_size > 0),
    created_at timestamptz NOT NULL DEFAULT now(),
    revoked_at timestamptz
);

CREATE TABLE source_snapshot_images (
    id text PRIMARY KEY,
    snapshot_id text NOT NULL REFERENCES source_snapshots(id),
    position integer NOT NULL CHECK (position >= 0),
    original_url text NOT NULL,
    source_url text NOT NULL,
    caption text,
    alt text,
    credit text,
    rights jsonb NOT NULL DEFAULT '{}'::jsonb,
    provenance text NOT NULL,
    declared_width integer,
    declared_height integer,
    asset_id text REFERENCES media_assets(id),
    original_hash text,
    storage_allowed boolean NOT NULL,
    publication_allowed boolean NOT NULL,
    outcome text NOT NULL DEFAULT 'private',
    UNIQUE (snapshot_id, position)
);
CREATE INDEX source_snapshot_images_asset ON source_snapshot_images (asset_id);

CREATE TABLE source_retrieval_observations (
    id bigserial PRIMARY KEY,
    report_id text NOT NULL REFERENCES feed_reports(id),
    snapshot_id text REFERENCES source_snapshots(id),
    observed_at timestamptz NOT NULL DEFAULT now(),
    outcome text NOT NULL,
    method text,
    detail jsonb NOT NULL DEFAULT '{}'::jsonb
);
CREATE INDEX source_retrieval_observations_report
    ON source_retrieval_observations (report_id, observed_at DESC);

-- Host reservations coordinate rate limits across workers.
CREATE TABLE retrieval_host_limits (
    host text PRIMARY KEY,
    next_request_at timestamptz NOT NULL
);

-- Reader access is limited to assets referenced by a current, nonwithdrawn article.
-- The candidate identifier in the URL binds the published use to its own rights record.
CREATE VIEW published_media_assets AS
SELECT DISTINCT a.id AS asset_id, i.id AS candidate_id, s.source_id,
       a.object_key, a.media_type, a.byte_size, a.content_hash,
       s.policy_version, s.canonical_url, i.original_url, link.url AS public_url
FROM articles ar
CROSS JOIN LATERAL (
    SELECT ar.content->'image'->>'url' AS url
    UNION ALL
    SELECT elem->'image'->>'url'
    FROM jsonb_array_elements(
        CASE WHEN jsonb_typeof(ar.content->'inlineMedia') = 'array'
             THEN ar.content->'inlineMedia' ELSE '[]'::jsonb END
    ) AS elem
) link
JOIN source_snapshot_images i
  ON split_part(link.url, '/v1/media/', 2) = i.asset_id || '?candidate=' || i.id
JOIN source_snapshots s ON s.id = i.snapshot_id
JOIN media_assets a ON a.id = i.asset_id
WHERE ar.withdrawal IS NULL
  AND i.storage_allowed AND i.publication_allowed
  AND s.body_model_allowed AND s.article_evidence_allowed
  AND a.revoked_at IS NULL;
