CREATE TABLE ops_stage_runs (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    stage text NOT NULL CHECK (stage IN ('poll','embedding','cluster','editor','retrieval','writer','review','edition','publication','safety','admin','release','backup')),
    trigger text NOT NULL CHECK (trigger IN ('scheduled','manual','retry','recovery')),
    started_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    finished_at timestamptz,
    outcome text NOT NULL DEFAULT 'running' CHECK (outcome IN ('running','succeeded','failed','deferred','cancelled','unknown')),
    reason_code text CHECK (reason_code ~ '^[a-z0-9_]{1,80}$'),
    counters jsonb NOT NULL DEFAULT '{}' CHECK (jsonb_typeof(counters) = 'object' AND octet_length(counters::text) <= 4096),
    release_id text CHECK (length(release_id) <= 100),
    CHECK ((outcome = 'running') = (finished_at IS NULL)),
    CHECK (finished_at IS NULL OR finished_at >= started_at)
);
CREATE INDEX ops_stage_runs_recent ON ops_stage_runs (stage, started_at DESC);
CREATE INDEX ops_stage_runs_open ON ops_stage_runs (started_at) WHERE outcome = 'running';

CREATE TABLE ops_pipeline_events (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    run_id uuid NOT NULL REFERENCES ops_stage_runs(id),
    transition text NOT NULL CHECK (transition IN ('started','finished')),
    occurred_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    schema_version smallint NOT NULL DEFAULT 1 CHECK (schema_version > 0),
    UNIQUE (run_id, transition)
);
CREATE INDEX ops_pipeline_events_run ON ops_pipeline_events (run_id, occurred_at);

CREATE TABLE ops_feed_poll_attempts (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    run_id uuid NOT NULL REFERENCES ops_stage_runs(id),
    source_id text NOT NULL CHECK (length(source_id) BETWEEN 1 AND 200),
    scheduled_at timestamptz,
    started_at timestamptz NOT NULL,
    finished_at timestamptz NOT NULL CHECK (finished_at >= started_at),
    outcome text NOT NULL CHECK (outcome IN ('modified','not_modified','error')),
    reason_code text CHECK (reason_code ~ '^[a-z0-9_]{1,80}$'),
    fetched_count integer CHECK (fetched_count >= 0),
    inserted_count integer NOT NULL CHECK (inserted_count >= 0),
    next_poll_at timestamptz NOT NULL,
    UNIQUE (run_id, source_id)
);
CREATE INDEX ops_feed_poll_attempts_source ON ops_feed_poll_attempts (source_id, started_at DESC);
CREATE INDEX ops_feed_poll_attempts_run ON ops_feed_poll_attempts (run_id);
