-- red-letter: additive-rollback
-- Recent ranges across all stages/sources cannot use a leading identity key.
-- BRIN keeps the append-only ledgers cheap to write and index during upgrades.
CREATE INDEX ops_stage_runs_time ON ops_stage_runs USING brin(started_at);
CREATE INDEX ops_feed_poll_attempts_time ON ops_feed_poll_attempts USING brin(started_at);
CREATE INDEX source_retrieval_observations_time ON source_retrieval_observations USING brin(observed_at);
CREATE INDEX newsroom_job_attempts_time ON newsroom_job_attempts USING brin(started_at);
CREATE INDEX newsroom_reviews_time ON newsroom_reviews USING brin(created_at);
CREATE INDEX newsroom_drafts_time ON newsroom_drafts USING brin(created_at);
CREATE INDEX report_embeddings_time ON report_embeddings USING brin(created_at);
CREATE INDEX discovery_clusters_time ON discovery_clusters USING brin(created_at);
CREATE INDEX feed_reports_eligible_event_time ON feed_reports ((coalesce(source_published_at,discovered_at)))
    WHERE embedding_allowed;

-- A rejected reservation consumes no provider request. Keep it separate
-- from model-call quota accounting and record the exact local reason.
CREATE TABLE ops_model_deferrals (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    occurred_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    role text NOT NULL CHECK (role IN ('editor','writer','validator','edition')),
    model text NOT NULL CHECK (model IN ('gemini-3.8-flash','gemini-3.5-flash-lite','gemini-3.1-flash-lite','other')),
    reason_code text NOT NULL CHECK (reason_code IN ('daily_limit','edition_limit','minute_limit','provider_429','provider_unavailable','provider_auth','provider_backoff','paused','credential_unconfigured','other')),
    retry_seconds bigint NOT NULL CHECK (retry_seconds > 0)
);
CREATE INDEX ops_model_deferrals_time ON ops_model_deferrals USING brin(occurred_at);
