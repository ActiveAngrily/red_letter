CREATE EXTENSION IF NOT EXISTS vector;

ALTER TABLE feed_health
    ADD COLUMN feed_url text,
    ADD COLUMN next_poll_at timestamptz,
    ADD COLUMN poll_interval_minutes integer,
    ADD COLUMN consecutive_failures integer NOT NULL DEFAULT 0,
    ADD COLUMN etag text,
    ADD COLUMN last_modified text,
    ADD COLUMN last_status text;

ALTER TABLE feed_reports
    ADD COLUMN metadata_hash text,
    ADD COLUMN embedding_input_hash text,
    ADD COLUMN metadata_updated_at timestamptz,
    ADD COLUMN language text,
    ADD COLUMN original_url text,
    ADD COLUMN embedding_allowed boolean NOT NULL DEFAULT false,
    ADD COLUMN independence_group text,
    ADD COLUMN syndication_group text;

ALTER TABLE feed_sightings
    ADD COLUMN feed_url text,
    ADD COLUMN original_url text,
    ADD COLUMN last_seen_at timestamptz;
UPDATE feed_sightings SET last_seen_at = first_seen_at;

CREATE TABLE feed_report_revisions (
    report_id text NOT NULL REFERENCES feed_reports(id),
    source_id text NOT NULL,
    metadata_hash text NOT NULL,
    metadata jsonb NOT NULL,
    observed_at timestamptz NOT NULL,
    PRIMARY KEY (report_id, source_id, metadata_hash)
);

CREATE TABLE report_embeddings (
    input_hash text NOT NULL,
    model text NOT NULL,
    input_text text NOT NULL,
    dimensions integer NOT NULL CHECK (dimensions > 0),
    embedding vector NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (input_hash, model),
    CHECK (vector_dims(embedding) = dimensions)
);

CREATE TABLE discovery_clusters (
    id text PRIMARY KEY,
    anchor_report_id text NOT NULL REFERENCES feed_reports(id),
    created_at timestamptz NOT NULL DEFAULT now(),
    last_activity_at timestamptz NOT NULL,
    headline text NOT NULL,
    section text NOT NULL,
    current_snapshot_id text
);

CREATE TABLE discovery_cluster_reports (
    cluster_id text NOT NULL REFERENCES discovery_clusters(id),
    report_id text NOT NULL UNIQUE REFERENCES feed_reports(id),
    joined_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (cluster_id, report_id)
);

CREATE TABLE discovery_cluster_snapshots (
    id text PRIMARY KEY,
    cluster_id text NOT NULL REFERENCES discovery_clusters(id),
    version integer NOT NULL CHECK (version > 0),
    fingerprint text NOT NULL,
    headline text NOT NULL,
    description text,
    section text NOT NULL,
    last_activity_at timestamptz NOT NULL,
    publisher_count integer NOT NULL,
    independent_count integer NOT NULL,
    possible_duplicates boolean NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (cluster_id, version)
);

ALTER TABLE discovery_clusters ADD CONSTRAINT discovery_clusters_current_snapshot_fk
    FOREIGN KEY (current_snapshot_id) REFERENCES discovery_cluster_snapshots(id);

CREATE TABLE discovery_snapshot_reports (
    snapshot_id text NOT NULL REFERENCES discovery_cluster_snapshots(id),
    report_id text NOT NULL REFERENCES feed_reports(id),
    position integer NOT NULL CHECK (position >= 0),
    metadata_hash text NOT NULL,
    report jsonb NOT NULL,
    PRIMARY KEY (snapshot_id, report_id),
    UNIQUE (snapshot_id, position)
);

CREATE INDEX feed_reports_embedding_pending ON feed_reports (discovered_at, id)
    WHERE embedding_allowed AND embedding_input_hash IS NOT NULL;
CREATE INDEX discovery_clusters_activity ON discovery_clusters (last_activity_at DESC);
CREATE INDEX discovery_cluster_reports_report ON discovery_cluster_reports (report_id);
CREATE INDEX report_embeddings_model ON report_embeddings (model, input_hash);
