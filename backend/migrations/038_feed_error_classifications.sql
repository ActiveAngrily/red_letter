-- red-letter: additive-rollback
-- Older binaries emit a subset of these codes and can use the widened constraint.
ALTER TABLE feed_health DROP CONSTRAINT feed_health_error_code_check,
    ADD CONSTRAINT feed_health_error_code_check CHECK (error_code IS NULL OR error_code IN (
        'timeout', 'http_5xx', 'http_4xx', 'http_error', 'redirect',
        'request_error', 'oversized', 'invalid_xml', 'invalid_feed', 'source_error',
        'http_429', 'host_backoff', 'dns_timeout', 'unsafe_address'
    ));
CREATE INDEX feed_poll_attempts_time ON feed_poll_attempts USING brin(started_at);
CREATE INDEX feed_poll_attempts_expired_time ON feed_poll_attempts(finished_at) WHERE outcome='expired';
