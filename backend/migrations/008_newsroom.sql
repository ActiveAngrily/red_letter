-- Durable editorial decisions, work, evidence and publication planning.
CREATE TABLE newsroom_assignments (
    id text PRIMARY KEY,
    article_id text NOT NULL UNIQUE,
    cluster_id text NOT NULL REFERENCES discovery_clusters(id),
    angle_key text NOT NULL,
    current_version integer NOT NULL CHECK (current_version > 0),
    next_recheck_at timestamptz NOT NULL DEFAULT now(),
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (cluster_id, angle_key)
);
CREATE TABLE newsroom_assignment_versions (
    assignment_id text NOT NULL REFERENCES newsroom_assignments(id),
    version integer NOT NULL CHECK (version > 0),
    cluster_snapshot_id text NOT NULL REFERENCES discovery_cluster_snapshots(id),
    edition_slot timestamptz NOT NULL,
    deadline timestamptz NOT NULL,
    kind text NOT NULL CHECK (kind IN ('news','urgent','opinion')),
    priority integer NOT NULL CHECK (priority BETWEEN 1 AND 100),
    sections text[] NOT NULL,
    commission jsonb NOT NULL,
    status text NOT NULL CHECK (status IN
        ('commissioned','retrieving','evidence_ready','drafting','validating','ready','held','staged','published','superseded')),
    evidence jsonb,
    failures jsonb NOT NULL DEFAULT '[]',
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (assignment_id, version)
);
CREATE TABLE newsroom_assignment_sources (
    assignment_id text NOT NULL,
    version integer NOT NULL,
    report_id text NOT NULL REFERENCES feed_reports(id),
    position integer NOT NULL CHECK (position >= 0),
    selected boolean NOT NULL,
    snapshot_id text REFERENCES source_snapshots(id),
    outcome text,
    detail jsonb NOT NULL DEFAULT '{}',
    PRIMARY KEY (assignment_id, version, report_id),
    UNIQUE (assignment_id, version, position),
    FOREIGN KEY (assignment_id, version) REFERENCES newsroom_assignment_versions(assignment_id, version)
);
CREATE TABLE newsroom_jobs (
    key text PRIMARY KEY,
    kind text NOT NULL CHECK (kind IN ('writer','revalidate')),
    assignment_id text NOT NULL REFERENCES newsroom_assignments(id),
    version integer NOT NULL,
    state text NOT NULL CHECK (state IN ('pending','running','succeeded','held')),
    priority integer NOT NULL,
    due_at timestamptz NOT NULL DEFAULT now(),
    attempts integer NOT NULL DEFAULT 0,
    lease_token text,
    lease_until timestamptz,
    reason text,
    updated_at timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (assignment_id, version) REFERENCES newsroom_assignment_versions(assignment_id, version)
);
CREATE INDEX newsroom_jobs_due ON newsroom_jobs (priority DESC, due_at)
    WHERE state IN ('pending','running');
CREATE TABLE newsroom_events (
    id bigserial PRIMARY KEY,
    occurred_at timestamptz NOT NULL DEFAULT now(),
    assignment_id text,
    job_key text,
    event text NOT NULL,
    detail jsonb NOT NULL DEFAULT '{}'
);
CREATE TABLE newsroom_drafts (
    id text PRIMARY KEY,
    assignment_id text NOT NULL,
    version integer NOT NULL,
    attempt integer NOT NULL CHECK (attempt > 0),
    model_output jsonb NOT NULL,
    article jsonb NOT NULL,
    entry jsonb NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (assignment_id, version, attempt),
    FOREIGN KEY (assignment_id, version) REFERENCES newsroom_assignment_versions(assignment_id, version)
);
CREATE TABLE newsroom_reviews (
    id text PRIMARY KEY,
    draft_id text NOT NULL REFERENCES newsroom_drafts(id),
    decision text NOT NULL CHECK (decision IN ('approve','hold','rewrite')),
    reasons jsonb NOT NULL,
    result jsonb NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE newsroom_dependencies (
    assignment_id text NOT NULL,
    version integer NOT NULL,
    draft_id text NOT NULL REFERENCES newsroom_drafts(id),
    snapshot_id text NOT NULL REFERENCES source_snapshots(id),
    report_id text NOT NULL REFERENCES feed_reports(id),
    claims jsonb NOT NULL,
    PRIMARY KEY (draft_id, snapshot_id),
    FOREIGN KEY (assignment_id, version) REFERENCES newsroom_assignment_versions(assignment_id, version)
);
CREATE INDEX newsroom_dependencies_report ON newsroom_dependencies (report_id);
CREATE TABLE newsroom_edition_plans (
    slot timestamptz PRIMARY KEY,
    id text NOT NULL UNIQUE,
    state text NOT NULL CHECK (state IN ('held','staged','published')),
    layout jsonb,
    detail jsonb NOT NULL DEFAULT '{}',
    updated_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE newsroom_model_calls (
    id bigserial PRIMARY KEY,
    role text NOT NULL CHECK (role IN ('editor','writer','validator','edition')),
    assignment_id text,
    lineage jsonb NOT NULL,
    input jsonb NOT NULL,
    output jsonb,
    error text,
    elapsed_ms bigint NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX newsroom_versions_inventory ON newsroom_assignment_versions (edition_slot, status, priority DESC);

CREATE INDEX newsroom_assignments_recheck ON newsroom_assignments (next_recheck_at);
