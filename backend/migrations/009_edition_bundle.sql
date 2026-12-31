-- Ordinary articles remain private until the complete edition is activated.
ALTER TABLE staged_editions
    ADD COLUMN bundle jsonb CHECK (bundle IS NULL OR jsonb_typeof(bundle) = 'array');

-- Keep the evidence used for each published revision available for later
-- eligibility checks and editorial cutoff decisions.
CREATE TABLE article_revision_evidence (
    article_id text NOT NULL,
    revision integer NOT NULL,
    evidence_at timestamptz NOT NULL,
    assignment_id text,
    snapshot_ids text[] NOT NULL CHECK (cardinality(snapshot_ids) > 0),
    image_candidate_ids text[] NOT NULL DEFAULT ARRAY[]::text[],
    PRIMARY KEY (article_id, revision),
    FOREIGN KEY (article_id, revision) REFERENCES article_revisions(article_id, revision)
);
