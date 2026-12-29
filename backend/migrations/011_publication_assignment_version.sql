-- Retain the editorial assignment version used for each published revision.
ALTER TABLE article_revision_evidence
    ADD COLUMN assignment_version integer CHECK (assignment_version > 0),
    ADD CONSTRAINT publication_assignment_version_requires_id
        CHECK (assignment_version IS NULL OR assignment_id IS NOT NULL),
    ADD CONSTRAINT publication_assignment_version_fk
        FOREIGN KEY (assignment_id, assignment_version)
        REFERENCES newsroom_assignment_versions (assignment_id, version);
