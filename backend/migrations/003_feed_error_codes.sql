ALTER TABLE feed_health
    ADD COLUMN error_code text
    CHECK (error_code IS NULL OR error_code IN (
        'timeout', 'http_5xx', 'http_4xx', 'http_error', 'redirect',
        'request_error', 'oversized', 'invalid_xml', 'invalid_feed', 'source_error'
    ));
