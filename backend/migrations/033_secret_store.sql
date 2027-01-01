-- Values live in the protected filesystem store. This database records only
-- immutable version metadata and the current reference.
CREATE TABLE credential_versions (
    purpose text NOT NULL,
    version text NOT NULL CHECK (version ~ '^[0-9a-f]{64}$'),
    origin text NOT NULL,
    verified_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (purpose, version)
);
CREATE TABLE credential_active (
    purpose text PRIMARY KEY,
    version text,
    updated_at timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (purpose, version) REFERENCES credential_versions(purpose, version)
);
