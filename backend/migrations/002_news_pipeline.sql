CREATE TABLE feed_reports (
    id text PRIMARY KEY,
    url text NOT NULL UNIQUE,
    source_id text NOT NULL,
    publisher text NOT NULL,
    headline text NOT NULL,
    summary text,
    source_published_at timestamptz,
    discovered_at timestamptz NOT NULL DEFAULT now(),
    section text NOT NULL CHECK (section IN ('world','india','politics','business','tech','sports','culture'))
);

CREATE TABLE news_clusters (
    id text PRIMARY KEY,
    anchor_report_id text NOT NULL REFERENCES feed_reports(id),
    created_at timestamptz NOT NULL DEFAULT now(),
    retry_after timestamptz NOT NULL DEFAULT '-infinity'
);

CREATE TABLE news_cluster_reports (
    cluster_id text NOT NULL REFERENCES news_clusters(id),
    report_id text NOT NULL UNIQUE REFERENCES feed_reports(id),
    PRIMARY KEY (cluster_id, report_id)
);

CREATE TABLE news_drafts (
    article_id text PRIMARY KEY,
    cluster_id text NOT NULL UNIQUE REFERENCES news_clusters(id),
    evidence_at timestamptz NOT NULL,
    content jsonb NOT NULL,
    evidence jsonb NOT NULL,
    requires_review boolean NOT NULL DEFAULT false,
    approved_at timestamptz
);

CREATE TABLE feed_health (
    source_id text PRIMARY KEY,
    attempted_at timestamptz NOT NULL,
    succeeded_at timestamptz,
    report_count integer NOT NULL CHECK (report_count >= 0),
    new_count integer NOT NULL CHECK (new_count >= 0),
    state text NOT NULL CHECK (state IN ('ok','error'))
);

CREATE INDEX feed_reports_discovered ON feed_reports (discovered_at DESC, section, id);
CREATE INDEX news_clusters_recent ON news_clusters (created_at DESC);
CREATE INDEX news_drafts_cutoff ON news_drafts (evidence_at DESC);
