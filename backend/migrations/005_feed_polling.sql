CREATE TABLE feed_sightings (
    source_id text NOT NULL,
    report_id text NOT NULL REFERENCES feed_reports(id) ON DELETE CASCADE,
    first_seen_at timestamptz NOT NULL,
    source_published_at timestamptz,
    PRIMARY KEY (source_id, report_id)
);

INSERT INTO feed_sightings (source_id, report_id, first_seen_at, source_published_at)
SELECT source_id, id, discovered_at, source_published_at FROM feed_reports;

CREATE INDEX feed_sightings_recent ON feed_sightings (source_id, first_seen_at DESC);

ALTER TABLE feed_health
    ADD COLUMN last_error_at timestamptz,
    ADD COLUMN last_item_limit_at timestamptz;

UPDATE feed_health SET last_error_at = attempted_at WHERE state = 'error';
UPDATE feed_health SET last_item_limit_at = attempted_at WHERE report_count = 100;
