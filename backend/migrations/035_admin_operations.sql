CREATE TABLE ops_admin_operations (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    kind text NOT NULL CHECK (kind IN ('poll','stage','publish')),
    actor text NOT NULL CHECK (length(actor) BETWEEN 1 AND 200),
    requested_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    state text NOT NULL DEFAULT 'pending' CHECK (state IN ('pending','running','succeeded','failed')),
    attempts integer NOT NULL DEFAULT 0 CHECK (attempts BETWEEN 0 AND 3),
    lease_token text,
    lease_until timestamptz,
    finished_at timestamptz,
    result jsonb CHECK (result IS NULL OR octet_length(result::text) <= 131072),
    CHECK ((state = 'running') = (lease_token IS NOT NULL AND lease_until IS NOT NULL)),
    CHECK ((state IN ('succeeded','failed')) = (finished_at IS NOT NULL))
);
CREATE INDEX ops_admin_operations_due ON ops_admin_operations (requested_at)
    WHERE state IN ('pending','running');
