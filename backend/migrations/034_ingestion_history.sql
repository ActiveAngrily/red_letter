-- Per-registration scheduling and leases survive worker interruption.
CREATE TABLE feed_poll_jobs (
    source_id text PRIMARY KEY,
    feed_url text NOT NULL,
    due_at timestamptz NOT NULL,
    lease_token text,
    lease_until timestamptz,
    attempt_count bigint NOT NULL DEFAULT 0 CHECK (attempt_count >= 0),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CHECK ((lease_token IS NULL) = (lease_until IS NULL))
);
CREATE INDEX feed_poll_jobs_due ON feed_poll_jobs(due_at, source_id);
CREATE TABLE feed_poll_attempts (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    source_id text NOT NULL REFERENCES feed_poll_jobs(source_id),
    lease_token text NOT NULL,
    scheduled_at timestamptz NOT NULL,
    started_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    finished_at timestamptz,
    outcome text NOT NULL DEFAULT 'running'
        CHECK (outcome IN ('running','modified','not_modified','error','expired','superseded')),
    reason_code text,
    UNIQUE (source_id, lease_token),
    CHECK ((outcome = 'running') = (finished_at IS NULL))
);
CREATE INDEX feed_poll_attempts_source ON feed_poll_attempts(source_id, started_at DESC);
ALTER TABLE feed_report_revisions ADD COLUMN first_seen_at timestamptz;
UPDATE feed_report_revisions SET first_seen_at=observed_at;
ALTER TABLE feed_report_revisions ALTER COLUMN first_seen_at SET NOT NULL;
ALTER TABLE feed_report_revisions ALTER COLUMN first_seen_at SET DEFAULT now();
-- A metadata value can recur. Every successful observation remains distinct.
CREATE TABLE feed_report_observations (
    attempt_id uuid NOT NULL REFERENCES feed_poll_attempts(id),
    report_id text NOT NULL REFERENCES feed_reports(id),
    source_id text NOT NULL,
    metadata_hash text NOT NULL,
    observed_at timestamptz NOT NULL,
    source_published_at timestamptz,
    PRIMARY KEY (attempt_id, report_id)
);
CREATE INDEX feed_report_observations_report ON feed_report_observations(report_id, observed_at DESC);
-- Membership changes never rewrite frozen discovery snapshots.
CREATE TABLE discovery_membership_events (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    report_id text NOT NULL REFERENCES feed_reports(id),
    from_cluster_id text REFERENCES discovery_clusters(id),
    to_cluster_id text NOT NULL REFERENCES discovery_clusters(id),
    reason text NOT NULL CHECK (reason IN ('classified','merged','split')),
    model text NOT NULL,
    threshold double precision NOT NULL CHECK (threshold BETWEEN 0 AND 1),
    occurred_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX discovery_membership_events_report ON discovery_membership_events(report_id, id);
CREATE TABLE discovery_membership_checks (
    report_id text PRIMARY KEY REFERENCES feed_reports(id),
    cluster_id text NOT NULL REFERENCES discovery_clusters(id),
    metadata_hash text NOT NULL,
    anchor_hash text NOT NULL,
    model text NOT NULL,
    threshold double precision NOT NULL CHECK (threshold BETWEEN 0 AND 1),
    checked_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
-- Short-lived work leases protect external embedding calls without holding a DB transaction.
CREATE TABLE discovery_work_leases (
    kind text PRIMARY KEY,
    token text NOT NULL,
    expires_at timestamptz NOT NULL
);
