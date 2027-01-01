-- Preserve the text authorization separately from retrieval and image settings.
-- The application backfills only snapshots whose legacy policy hash matches
-- the configured source policy. Unmatched history remains fail-closed.
ALTER TABLE source_snapshots ADD COLUMN text_authorization_version text;

-- An extractor upgrade does not revoke a previously published photograph.
CREATE OR REPLACE VIEW published_media_assets AS
SELECT DISTINCT a.id AS asset_id, i.id AS candidate_id, s.source_id,
       a.object_key, a.media_type, a.byte_size, a.content_hash,
       s.policy_version, s.canonical_url, i.original_url, link.url AS public_url
FROM articles ar
JOIN article_revision_evidence e ON e.article_id = ar.id AND e.revision = ar.revision
CROSS JOIN LATERAL (
    SELECT ar.content->'image'->>'url' AS url
    UNION ALL
    SELECT elem->'image'->>'url'
    FROM jsonb_array_elements(
        CASE WHEN jsonb_typeof(ar.content->'inlineMedia') = 'array'
             THEN ar.content->'inlineMedia' ELSE '[]'::jsonb END
    ) AS elem
) link
JOIN source_snapshot_images i
  ON split_part(link.url, '/v1/media/', 2) = i.asset_id || '?candidate=' || i.id
 AND i.id = ANY(e.image_candidate_ids) AND i.snapshot_id = ANY(e.snapshot_ids)
JOIN source_snapshots s ON s.id = i.snapshot_id
JOIN media_assets a ON a.id = i.asset_id
WHERE ar.withdrawal IS NULL AND i.storage_allowed AND i.publication_allowed
  AND s.body_model_allowed AND s.article_evidence_allowed AND s.images_discovered
  AND a.revoked_at IS NULL;
