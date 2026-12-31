-- A monotonic membership cursor survives duplicate reports and worker restarts.
ALTER TABLE news_cluster_reports ADD COLUMN sequence bigint GENERATED ALWAYS AS IDENTITY;
CREATE UNIQUE INDEX news_cluster_reports_sequence ON news_cluster_reports (sequence);
CREATE INDEX news_cluster_reports_cluster_sequence ON news_cluster_reports (cluster_id, sequence);
CREATE TABLE news_live_progress (
    article_id text PRIMARY KEY REFERENCES articles(id),
    last_sequence bigint NOT NULL DEFAULT 0,
    baseline timestamptz,
    publishers jsonb NOT NULL DEFAULT '[]'::jsonb,
    live_term_at timestamptz,
    pending_ids text[] NOT NULL DEFAULT ARRAY[]::text[],
    saturated boolean NOT NULL DEFAULT false
);
