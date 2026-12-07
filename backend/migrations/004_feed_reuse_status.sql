ALTER TABLE feed_reports
    ADD COLUMN public_reuse boolean NOT NULL DEFAULT false;

ALTER TABLE feed_reports
    ADD COLUMN synthesis_allowed boolean NOT NULL DEFAULT false;

CREATE INDEX feed_reports_reuse_status
    ON feed_reports (public_reuse, synthesis_allowed, discovered_at DESC, section);
