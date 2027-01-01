-- Lease generations fence workers even across process restarts. Attempt records
-- retain each claim and its terminal outcome independently of the current job.
ALTER TABLE newsroom_jobs
    ADD COLUMN lease_generation bigint NOT NULL DEFAULT 0 CHECK (lease_generation >= 0),
    ADD COLUMN first_started_at timestamptz,
    ADD COLUMN failure_count integer NOT NULL DEFAULT 0 CHECK (failure_count >= 0);
CREATE TABLE newsroom_job_attempts (
    job_key text NOT NULL REFERENCES newsroom_jobs(key),
    generation bigint NOT NULL CHECK (generation > 0),
    started_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    finished_at timestamptz,
    outcome text NOT NULL DEFAULT 'running'
        CHECK (outcome IN ('running','succeeded','retry','deferred','held','abandoned')),
    reason text CHECK (length(reason) <= 500),
    PRIMARY KEY (job_key,generation),
    CHECK ((outcome='running') = (finished_at IS NULL))
);
CREATE INDEX newsroom_job_attempts_open ON newsroom_job_attempts(started_at)
    WHERE outcome='running';

-- Historical calls retain their original quota accounting. Their lifecycle and
-- usage were not recorded and are deliberately left unknown.
ALTER TABLE newsroom_model_calls
    ADD COLUMN lifecycle text NOT NULL DEFAULT 'unknown'
        CHECK (lifecycle IN ('unknown','reserved','dispatched','received','parsed','accepted','rejected','failed')),
    ADD COLUMN dispatched_at timestamptz,
    ADD COLUMN received_at timestamptz,
    ADD COLUMN finished_at timestamptz,
    ADD COLUMN provider_request_id text CHECK (length(provider_request_id) <= 200),
    ADD COLUMN response_model text CHECK (length(response_model) <= 200),
    ADD COLUMN finish_reason text CHECK (length(finish_reason) <= 80),
    ADD COLUMN input_tokens bigint CHECK (input_tokens >= 0),
    ADD COLUMN output_tokens bigint CHECK (output_tokens >= 0),
    ADD COLUMN reasoning_tokens bigint CHECK (reasoning_tokens >= 0),
    ADD COLUMN http_status integer CHECK (http_status BETWEEN 100 AND 599),
    ADD COLUMN retry_at timestamptz,
    ADD COLUMN reason_code text CHECK (length(reason_code) <= 80),
    ADD COLUMN accepted_count integer CHECK (accepted_count >= 0);
CREATE INDEX newsroom_model_calls_lifecycle ON newsroom_model_calls(lifecycle,created_at);

-- Approval is tied to the exact editorial contract and source context.
ALTER TABLE newsroom_reviews
    ADD COLUMN policy_version text,
    ADD COLUMN context_hash text,
    ADD COLUMN model_call_id bigint REFERENCES newsroom_model_calls(id);
ALTER TABLE newsroom_drafts
    ADD COLUMN model_call_id bigint REFERENCES newsroom_model_calls(id),
    ADD COLUMN context_hash text;
