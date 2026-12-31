CREATE VIEW reviewed_draft_citations AS
SELECT d.id AS draft_id, p.number AS paragraph, ref.number AS position,
       dep.report_id AS source_id
FROM newsroom_drafts d
JOIN newsroom_reviews review ON review.draft_id = d.id AND review.decision = 'approve'
CROSS JOIN LATERAL jsonb_array_elements(
    CASE WHEN jsonb_typeof(d.model_output->'paragraphs') = 'array'
         THEN d.model_output->'paragraphs' ELSE '[]'::jsonb END
) WITH ORDINALITY AS p(value, number)
CROSS JOIN LATERAL jsonb_array_elements(
    CASE WHEN jsonb_typeof(p.value->'evidence') = 'array'
         THEN p.value->'evidence' ELSE '[]'::jsonb END
) WITH ORDINALITY AS ref(value, number)
JOIN newsroom_dependencies dep ON dep.draft_id = d.id
  AND dep.snapshot_id = ref.value->>'snapshotId'
  AND dep.claims @> jsonb_build_array(jsonb_build_object(
      'paragraph', p.number, 'blockIds', ref.value->'blockIds'))
WHERE d.article->>'bodyMarkdown' = (
    SELECT string_agg(trim(item.value->>'text'), E'\n\n' ORDER BY item.number)
    FROM jsonb_array_elements(
        CASE WHEN jsonb_typeof(d.model_output->'paragraphs') = 'array'
             THEN d.model_output->'paragraphs' ELSE '[]'::jsonb END
    )
      WITH ORDINALITY AS item(value, number)
);

CREATE VIEW published_article_citations AS
SELECT a.id AS article_id, a.revision, refs.paragraph, refs.position, refs.source_id
FROM articles a
JOIN article_revision_evidence e ON e.article_id = a.id AND e.revision = a.revision
JOIN newsroom_drafts d ON d.assignment_id = e.assignment_id
  AND d.version = e.assignment_version
  AND d.article - 'publishedAt' - 'updatedAt' = a.content - 'publishedAt' - 'updatedAt'
  AND d.entry->'snapshotIds' = to_jsonb(e.snapshot_ids)
JOIN reviewed_draft_citations refs ON refs.draft_id = d.id
WHERE a.withdrawal IS NULL;
