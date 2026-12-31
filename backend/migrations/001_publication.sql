CREATE TABLE articles (
    id text PRIMARY KEY,
    revision integer NOT NULL CHECK (revision > 0),
    content jsonb NOT NULL,
    withdrawal jsonb
);

CREATE TABLE article_revisions (
    article_id text NOT NULL REFERENCES articles(id),
    revision integer NOT NULL CHECK (revision > 0),
    content jsonb NOT NULL,
    PRIMARY KEY (article_id, revision)
);

CREATE TABLE editions (
    id text PRIMARY KEY,
    scheduled_at timestamptz NOT NULL UNIQUE,
    published_at timestamptz NOT NULL,
    groups jsonb NOT NULL,
    CHECK (published_at >= scheduled_at)
);

CREATE TABLE live_events (
    id text PRIMARY KEY,
    revision integer NOT NULL CHECK (revision > 0),
    content jsonb NOT NULL
);

CREATE TABLE briefing (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    id text NOT NULL,
    revision integer NOT NULL CHECK (revision > 0),
    content jsonb NOT NULL,
    changed_at timestamptz NOT NULL,
    invalidated_ids text[] NOT NULL DEFAULT ARRAY[]::text[]
);

CREATE TABLE article_aliases (
    alias text PRIMARY KEY,
    article_id text NOT NULL REFERENCES articles(id),
    CHECK (alias <> article_id)
);

CREATE TABLE live_revisions (
    event_id text NOT NULL REFERENCES live_events(id),
    revision integer NOT NULL CHECK (revision > 0),
    content jsonb NOT NULL,
    PRIMARY KEY (event_id, revision)
);

CREATE TABLE staged_editions (
    scheduled_at timestamptz PRIMARY KEY,
    content jsonb NOT NULL
);
