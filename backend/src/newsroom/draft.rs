use super::{
    arr, full_evidence_sufficient, pack_independence, primary_pack, sections, setting, strings,
    substantial_coverage, text, unique_texts,
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

fn plain_paragraph(value: &Value) -> Result<String> {
    let s = text(value, 4000)?;
    ensure!(
        !s.contains('\n')
            && !s.contains('\r')
            && !s.contains('<')
            && !s.contains('>')
            && !s.contains("](")
            && !s.starts_with('#')
            && !s.starts_with("- "),
        "Paragraph must be plain text"
    );
    Ok(s)
}
fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase)
        .collect()
}
fn copied(draft: &str, source: &str) -> bool {
    const N: usize = 14;
    let a = words(draft);
    let b = words(source);
    if a.len() < N || b.len() < N {
        return false;
    }
    let ngrams: HashSet<Vec<String>> = b.windows(N).map(|w| w.to_vec()).collect();
    a.windows(N).any(|w| ngrams.contains(w))
}
pub(super) struct CheckedDraft {
    pub(super) headline: String,
    pub(super) summary: String,
    pub(super) sections: Vec<String>,
    pub(super) kind: String,
    pub(super) paragraphs: Vec<String>,
    pub(super) claims: HashMap<String, Vec<Value>>,
    pub(super) source_order: Vec<String>,
    pub(super) paragraph_citations: Vec<Value>,
    pub(super) hero: Option<String>,
    pub(super) inline: Vec<(usize, String)>,
}

fn merge_citation(entries: &mut Vec<(String, Vec<String>)>, snapshot: String, blocks: Vec<String>) {
    if let Some((_, existing)) = entries.iter_mut().find(|(s, _)| s == &snapshot) {
        for block in blocks {
            if !existing.contains(&block) {
                existing.push(block);
            }
        }
    } else {
        entries.push((snapshot, blocks));
    }
}

// Some providers return a paragraph number as the target. Normalize only
// representations whose text and supplied evidence pass the full claim check.
pub(super) fn normalize_writer_draft(draft: Value, sources: &[Value]) -> Value {
    let normalize = || -> Result<Value> {
        let mut candidate = draft.clone();
        let count = arr(&candidate["paragraphs"])?.len();
        let claims = candidate["claims"]
            .as_array_mut()
            .context("Missing claims")?;
        let mut citations: Vec<Vec<(String, Vec<String>)>> = vec![Vec::new(); count];
        for claim in claims {
            let number = claim["target"].as_u64().or_else(|| {
                claim["target"].as_str().and_then(|s| {
                    if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) {
                        s.parse::<u64>().ok()
                    } else {
                        None
                    }
                })
            });
            if let Some(n) = number {
                ensure!(n > 0 && n <= count as u64, "Invalid claim paragraph");
                ensure!(
                    claim["paragraph"].is_null() || claim["paragraph"].as_u64() == Some(n),
                    "Conflicting claim paragraph"
                );
                claim["target"] = json!("paragraph");
                claim["paragraph"] = json!(n);
            }
            if claim["target"] != "paragraph" {
                continue;
            }
            let n = claim["paragraph"]
                .as_u64()
                .context("Missing claim paragraph")?;
            ensure!(n > 0 && n <= count as u64, "Invalid claim paragraph");
            let entries = &mut citations[n as usize - 1];
            for reference in arr(&claim["evidence"])? {
                let snapshot = text(&reference["snapshotId"], 128)?;
                let blocks = strings(&reference["blockIds"], 12)?;
                merge_citation(entries, snapshot, blocks);
            }
        }
        let paragraphs = candidate["paragraphs"]
            .as_array_mut()
            .context("Missing paragraphs")?;
        for (paragraph, entries) in paragraphs.iter_mut().zip(citations) {
            // New writer responses omit the redundant paragraph citation array.
            // Existing responses must still agree with their claim evidence.
            for reference in paragraph.get("evidence").map(arr).transpose()?.into_iter().flatten() {
                let snapshot = text(&reference["snapshotId"], 128)?;
                let blocks = strings(&reference["blockIds"], 12)?;
                ensure!(
                    entries
                        .iter()
                        .any(|(s, used)| s == &snapshot && blocks.iter().all(|b| used.contains(b))),
                    "Paragraph cites evidence absent from its claims"
                );
            }
            paragraph["evidence"] = json!(
                entries
                    .iter()
                    .map(|(snapshot, blocks)| { json!({"snapshotId":snapshot,"blockIds":blocks}) })
                    .collect::<Vec<_>>()
            );
        }
        check_claims(&candidate, sources)?;
        Ok(candidate)
    };
    normalize().unwrap_or(draft)
}

// Every published character belongs to an ordered claim segment. Each segment
// points to blocks actually included in the writer and reviewer context.
fn check_claims(draft: &Value, sources: &[Value]) -> Result<()> {
    let paragraphs = arr(&draft["paragraphs"])?;
    let mut targets = vec![
        text(&draft["headline"], 500)?,
        text(&draft["summary"], 1000)?,
    ];
    for p in paragraphs {
        targets.push(plain_paragraph(&p["text"])?);
    }
    let claims = arr(&draft["claims"])?;
    ensure!(
        !claims.is_empty() && claims.len() <= 300,
        "Invalid claim count"
    );
    let mut ids = HashSet::new();
    let mut segments: Vec<Vec<&str>> = vec![Vec::new(); targets.len()];
    let mut last_target = 0;
    let mut used: Vec<Vec<(String, Vec<String>)>> = vec![Vec::new(); paragraphs.len()];
    let mut all_blocks = HashSet::new();
    for p in paragraphs {
        for reference in arr(&p["evidence"])? {
            let snapshot = text(&reference["snapshotId"], 128)?;
            for block in strings(&reference["blockIds"], 12)? {
                all_blocks.insert((snapshot.clone(), block));
            }
        }
    }
    for claim in claims {
        ensure!(
            ids.insert(text(&claim["id"], 80)?),
            "Repeated claim identifier"
        );
        let target = match claim["target"].as_str() {
            Some("headline") => 0,
            Some("summary") => 1,
            Some("paragraph") => {
                let n = claim["paragraph"]
                    .as_u64()
                    .context("Missing claim paragraph")?;
                ensure!(
                    n > 0 && n <= paragraphs.len() as u64,
                    "Invalid claim paragraph"
                );
                n as usize + 1
            }
            _ => bail!("Invalid claim target"),
        };
        ensure!(target >= last_target, "Claims are out of target order");
        last_target = target;
        let segment = claim["text"].as_str().context("Missing claim text")?.trim();
        ensure!(
            !segment.is_empty() && segment.chars().count() <= 4000,
            "Invalid claim text"
        );
        segments[target].push(segment);
        let refs = arr(&claim["evidence"])?;
        ensure!(
            !refs.is_empty() && refs.len() <= 6,
            "Invalid claim evidence"
        );
        let mut seen = HashSet::new();
        for reference in refs {
            let snapshot = text(&reference["snapshotId"], 128)?;
            ensure!(seen.insert(snapshot.clone()), "Repeated claim source");
            let source = sources
                .iter()
                .find(|s| s["snapshotId"] == snapshot)
                .context("Claim refers to an unoffered source")?;
            let blocks = strings(&reference["blockIds"], 12)?;
            ensure!(!blocks.is_empty(), "Claim lacks evidence blocks");
            for block in &blocks {
                ensure!(
                    source["blocks"]
                        .as_array()
                        .is_some_and(|bs| bs.iter().any(|b| b["id"] == *block)),
                    "Claim refers to an unoffered evidence block"
                );
                ensure!(
                    all_blocks.contains(&(snapshot.clone(), block.clone())),
                    "Claim evidence is absent from paragraph citations"
                );
            }
            if target >= 2 {
                merge_citation(&mut used[target - 2], snapshot, blocks);
            }
        }
    }
    for (target, parts) in targets.iter().zip(segments) {
        ensure!(
            parts.join(" ") == *target,
            "Claim segments do not reproduce their target"
        );
    }
    for (paragraph, cited) in paragraphs.iter().zip(used) {
        let refs = arr(&paragraph["evidence"])?;
        ensure!(
            refs.len() == cited.len(),
            "Paragraph citation sources differ from claims"
        );
        for (reference, (snapshot, blocks)) in refs.iter().zip(cited) {
            ensure!(
                reference["snapshotId"] == snapshot
                    && strings(&reference["blockIds"], 12)? == blocks,
                "Paragraph citation order or blocks differ from claims"
            );
        }
    }
    Ok(())
}

pub(super) fn check_review_claims(
    review: &Value,
    draft: &Value,
    sources: &[Value],
    commission: &Value,
) -> Result<()> {
    let decision = text(&review["decision"], 20)?;
    ensure!(matches!(decision.as_str(), "approve" | "hold" | "rewrite"), "Invalid review decision");
    let reasons = unique_texts(&review["reasons"], 30, 2000)?;
    ensure!(decision == "approve" || !reasons.is_empty(), "Review needs reasons");
    if decision != "approve" {
        return Ok(());
    }
    let claims = arr(&draft["claims"])?;
    let decisions = arr(&review["claimDecisions"])?;
    ensure!(
        claims.len() == decisions.len(),
        "Approval must cover every claim"
    );
    let mut seen = HashSet::new();
    for decision in decisions {
        let claim_id = text(&decision["claimId"], 80)?;
        ensure!(seen.insert(claim_id.clone()), "Repeated claim review");
        let claim = claims
            .iter()
            .find(|c| c["id"] == claim_id)
            .context("Unknown reviewed claim")?;
        ensure!(
            decision["decision"] == "support",
            "Approval contains an unsupported claim"
        );
        text(&decision["reason"], 2000)?;
        let cited: Vec<_> = arr(&claim["evidence"])?
            .iter()
            .filter_map(|r| sources.iter().find(|p| p["snapshotId"] == r["snapshotId"]))
            .cloned()
            .collect();
        if pack_independence(&cited, commission) < 2 {
            ensure!(
                decision["attributionVerified"] == true,
                "Single-source claim lacks verified attribution"
            );
        }
    }
    Ok(())
}
pub(super) fn check_draft(draft: &Value, commission: &Value, packs: &[Value]) -> Result<CheckedDraft> {
    let headline = text(&draft["headline"], 500)?;
    let summary = text(&draft["summary"], 1000)?;
    let section = sections(&draft["sections"])?;
    let allowed = sections(&commission["sections"])?;
    ensure!(
        section.iter().all(|s| allowed.contains(s)),
        "Writer changed assigned sections"
    );
    let kind = text(&draft["kind"], 20)?;
    let expected = if commission["kind"] == "opinion" {
        "opinion"
    } else {
        "news"
    };
    ensure!(kind == expected, "Writer changed coverage kind");
    let paragraphs = arr(&draft["paragraphs"])?;
    ensure!(
        (2..=40).contains(&paragraphs.len()),
        "Article needs 2 to 40 paragraphs"
    );
    let mut body = Vec::new();
    let mut claims: HashMap<String, Vec<Value>> = HashMap::new();
    let mut cited = HashSet::new();
    let mut source_order = Vec::new();
    let mut paragraph_citations = Vec::new();
    for (index, p) in paragraphs.iter().enumerate() {
        let paragraph = plain_paragraph(&p["text"])?;
        let references = arr(&p["evidence"])?;
        ensure!(
            !references.is_empty() && references.len() <= 6,
            "Paragraph lacks bounded evidence"
        );
        let mut local = HashSet::new();
        let mut source_ids = Vec::new();
        for reference in references {
            let snapshot = text(&reference["snapshotId"], 128)?;
            ensure!(local.insert(snapshot.clone()), "Repeated paragraph source");
            let pack = packs
                .iter()
                .find(|p| p["snapshotId"].as_str() == Some(&snapshot))
                .context("Unknown evidence snapshot")?;
            let blocks = strings(&reference["blockIds"], 12)?;
            ensure!(!blocks.is_empty(), "Missing evidence block");
            for block in &blocks {
                ensure!(
                    pack["blocks"]
                        .as_array()
                        .is_some_and(|list| list.iter().any(|b| b["id"].as_str() == Some(block))),
                    "Unknown evidence block"
                );
            }
            claims
                .entry(snapshot.clone())
                .or_default()
                .push(json!({"paragraph":index+1,"blockIds":blocks}));
            source_ids.push(text(&pack["reportId"], 128)?);
            if cited.insert(snapshot.clone()) {
                source_order.push(snapshot);
            }
        }
        for pack in packs {
            if let Some(blocks) = pack["blocks"].as_array() {
                for block in blocks {
                    if let Some(s) = block["text"].as_str() {
                        ensure!(
                            !copied(&paragraph, s),
                            "Paragraph {} repeats source wording from {} block {}. Rewrite this material in your own sentence structure.",
                            index + 1,
                            pack["publisher"].as_str().unwrap_or("a supplied source"),
                            block["id"].as_str().unwrap_or("unknown")
                        );
                    }
                }
            }
        }
        body.push(paragraph);
        paragraph_citations.push(json!({"paragraph":index+1,"sourceIds":source_ids}));
    }
    check_claims(draft, packs)?;
    let cited_packs: Vec<_> = packs
        .iter()
        .filter(|p| {
            p["snapshotId"]
                .as_str()
                .is_some_and(|id| cited.contains(id))
        })
        .cloned()
        .collect();
    if setting("RED_LETTER_REQUIRE_FULL_ARTICLE_EVIDENCE").as_deref() == Some("true")
        && substantial_coverage(packs, commission)
    {
        ensure!(
            body.len() >= 4
                && body
                    .iter()
                    .map(|p| p.split_whitespace().count())
                    .sum::<usize>()
                    >= 160,
            "Substantial independent source material requires a developed report of at least four paragraphs and 160 words"
        );
    }
    ensure!(
        full_evidence_sufficient(&cited_packs),
        "Article must cite full-page or publisher API evidence"
    );
    if pack_independence(&cited_packs, commission) < 2 {
        let primary = primary_pack(&cited_packs, commission)
            .context("Cited evidence lacks independent sources")?;
        ensure!(
            cited_packs.len() == 1,
            "Primary exception permits only the named primary source"
        );
        let publisher = text(&primary["publisher"], 2000)?.to_lowercase();
        ensure!(
            body.iter().all(|p| p.to_lowercase().contains(&publisher))
                && (headline.to_lowercase().contains(&publisher)
                    || summary.to_lowercase().contains(&publisher)),
            "Primary-source claims require explicit publisher attribution"
        );
    }
    let eligible = |candidate: &str| {
        cited_packs.iter().any(|pack| {
            pack["images"].as_array().is_some_and(|images| {
                images.iter().any(|image| {
                    image["id"].as_str() == Some(candidate) && image["eligible"] == true
                })
            })
        })
    };
    let hero = text(&draft["heroImageId"], 128)
        .ok()
        .filter(|id| eligible(id));
    let mut images = HashSet::new();
    if let Some(h) = &hero {
        images.insert(h.clone());
    }
    let mut placements: Vec<_> = draft["inlineImages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let after = usize::try_from(item["afterParagraph"].as_u64()?).ok()?;
            let candidate = text(&item["candidateId"], 128).ok()?;
            (after > 0 && after <= body.len() && eligible(&candidate)).then_some((after, candidate))
        })
        .collect();
    placements.sort_by_key(|(after, _)| *after);
    let mut last = 0;
    let inline = placements
        .into_iter()
        .filter(|(after, candidate)| {
            if *after == last || !images.insert(candidate.clone()) {
                return false;
            }
            last = *after;
            true
        })
        .take(20)
        .collect();
    Ok(CheckedDraft {
        headline,
        summary,
        sections: section,
        kind,
        paragraphs: body,
        claims,
        source_order,
        paragraph_citations,
        hero,
        inline,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn citation_merge_preserves_first_mention_order() {
        let mut citations = Vec::new();
        merge_citation(&mut citations, "second".into(), vec!["b".into()]);
        merge_citation(&mut citations, "first".into(), vec!["a".into()]);
        merge_citation(&mut citations, "second".into(), vec!["c".into(), "b".into()]);
        assert_eq!(citations, vec![
            ("second".to_owned(), vec!["b".to_owned(), "c".to_owned()]),
            ("first".to_owned(), vec!["a".to_owned()]),
        ]);
    }
    #[test]
    fn copying_and_paragraph_boundaries_are_checked() {
        let source = "one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen";
        assert!(copied(source, source));
        assert!(!copied("a short phrase", source));
        assert!(plain_paragraph(&json!("A paragraph.")).is_ok());
        assert!(plain_paragraph(&json!("A paragraph.\nAnother.")).is_err());
        assert!(plain_paragraph(&json!("<script>bad</script>")).is_err());
    }
    #[test]
    fn draft_requires_real_evidence_and_independent_sources() {
        let commission = json!({"sections":["world"],"kind":"news","reports":[
            {"id":"r1","sourceId":"s1"},{"id":"r2","sourceId":"s2"}]});
        let packs = vec![
            json!({"snapshotId":"ss1","reportId":"r1","images":[],"blocks":[{"id":"b1","text":"First source information."}]}),
            json!({"snapshotId":"ss2","reportId":"r2","images":[],"blocks":[{"id":"b2","text":"Second source information."}]}),
        ];
        let with_claims = |mut draft: Value| {
            let paragraphs = draft["paragraphs"].as_array().unwrap();
            let first = paragraphs[0]["evidence"].clone();
            let mut claims = vec![
                json!({"id":"h","target":"headline","text":"Headline","evidence":first}),
                json!({"id":"s","target":"summary","text":"Summary","evidence":first}),
            ];
            for (index, p) in paragraphs.iter().enumerate() {
                claims.push(
                    json!({"id":format!("p{index}"),"target":"paragraph","paragraph":index+1,
                    "text":p["text"],"evidence":p["evidence"]}),
                );
            }
            draft["claims"] = json!(claims);
            draft
        };
        let draft = with_claims(
            json!({"headline":"Headline","summary":"Summary","sections":["world"],"kind":"news",
            "paragraphs":[{"text":"First passage.","evidence":[{"snapshotId":"ss1","blockIds":["b1"]}]},
              {"text":"Second passage.","evidence":[{"snapshotId":"ss2","blockIds":["b2"]}]}],
            "heroImageId":null,"inlineImages":[]}),
        );
        let checked = check_draft(&draft, &commission, &packs).unwrap();
        assert_eq!(checked.source_order, vec!["ss1", "ss2"]);
        let mut offered = packs.clone();
        offered[0]["blocks"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id":"b3","text":"Additional information."}));
        let mut alternate = draft.clone();
        alternate["claims"][2]["target"] = json!(1);
        alternate["claims"][2]["paragraph"] = Value::Null;
        alternate["claims"][2]["evidence"][0]["blockIds"] = json!(["b1", "b3"]);
        alternate["claims"][3]["target"] = json!("2");
        alternate["claims"][3]["paragraph"] = Value::Null;
        assert!(check_draft(&alternate, &commission, &offered).is_err());
        let normalized = normalize_writer_draft(alternate.clone(), &offered);
        assert_eq!(
            normalized["paragraphs"][0]["evidence"][0]["blockIds"],
            json!(["b1", "b3"])
        );
        assert!(check_draft(&normalized, &commission, &offered).is_ok());
        alternate["claims"][2]["evidence"][0]["blockIds"] = json!(["b1", "unoffered"]);
        assert!(
            check_draft(
                &normalize_writer_draft(alternate.clone(), &offered),
                &commission,
                &offered
            )
            .is_err()
        );
        alternate["claims"][2]["evidence"][0]["blockIds"] = json!(["b1"]);
        alternate["claims"][2]["paragraph"] = json!(2);
        assert!(
            check_draft(
                &normalize_writer_draft(alternate, &offered),
                &commission,
                &offered
            )
            .is_err()
        );
        let mut claims_only = draft.clone();
        for paragraph in claims_only["paragraphs"].as_array_mut().unwrap() {
            paragraph.as_object_mut().unwrap().remove("evidence");
        }
        assert!(check_draft(
            &normalize_writer_draft(claims_only, &offered), &commission, &offered
        ).is_ok());
        let mut extra = draft.clone();
        extra["paragraphs"][0]["evidence"][0]["blockIds"] = json!(["b1", "b3"]);
        assert!(
            check_draft(
                &normalize_writer_draft(extra, &offered),
                &commission,
                &offered
            )
            .is_err()
        );
        let mut missing = draft.clone();
        missing["paragraphs"][0]["evidence"] = json!([]);
        assert!(
            check_draft(
                &normalize_writer_draft(missing, &offered),
                &commission,
                &offered
            )
            .is_ok()
        );
        let mut pair = draft.clone();
        pair["claims"][2]["evidence"] = json!([
            {"snapshotId":"ss2","blockIds":["b2"]},{"snapshotId":"ss1","blockIds":["b1"]}
        ]);
        let pair = normalize_writer_draft(pair, &offered);
        assert_eq!(pair["paragraphs"][0]["evidence"][0]["snapshotId"], "ss2");
        assert!(check_draft(&pair, &commission, &offered).is_ok());
        let mut reordered = draft.clone();
        reordered["paragraphs"][0]["evidence"] = json!([
            {"snapshotId":"ss2","blockIds":["b2"]},{"snapshotId":"ss1","blockIds":["b1"]}
        ]);
        let reordered = with_claims(reordered);
        let checked = check_draft(&reordered, &commission, &packs).unwrap();
        assert_eq!(checked.source_order, vec!["ss2", "ss1"]);
        assert_eq!(
            checked.paragraph_citations,
            vec![
                json!({"paragraph":1,"sourceIds":["r2","r1"]}),
                json!({"paragraph":2,"sourceIds":["r2"]}),
            ]
        );
        let mut photos = packs.clone();
        photos[0]["images"] = json!([{"id":"photo","eligible":true}]);
        let mut illustrated = reordered.clone();
        illustrated["heroImageId"] = json!("photo");
        illustrated["inlineImages"] = json!([
            {"afterParagraph":1,"candidateId":"photo"},
            {"afterParagraph":2,"candidateId":"unknown"},
        ]);
        let checked = check_draft(&illustrated, &commission, &photos).unwrap();
        assert_eq!(checked.hero.as_deref(), Some("photo"));
        assert!(checked.inline.is_empty());
        let mut bad = draft.clone();
        bad["claims"][0]["evidence"][0]["blockIds"] = json!(["unoffered"]);
        assert!(check_draft(&bad, &commission, &packs).is_err());
        bad = draft.clone();
        bad["claims"][0]["text"] = json!("Invented headline");
        assert!(check_draft(&bad, &commission, &packs).is_err());
        bad = draft.clone();
        bad["paragraphs"][1]["evidence"][0]["blockIds"] = json!(["unknown"]);
        assert!(check_draft(&bad, &commission, &packs).is_err());
        bad = draft;
        bad["paragraphs"][1]["evidence"] = json!([{"snapshotId":"ss1","blockIds":["b1"]}]);
        assert!(check_draft(&bad, &commission, &packs).is_err());
    }
    #[test]
    fn approval_requires_each_claim_and_attribution_for_single_source() {
        let draft =
            json!({"claims":[{"id":"c","evidence":[{"snapshotId":"ss1","blockIds":["b1"]}]}]});
        let sources = vec![json!({"snapshotId":"ss1","reportId":"r1"})];
        let commission = json!({"reports":[{"id":"r1","sourceId":"s1"}]});
        let review = json!({"decision":"approve","reasons":[],"claimDecisions":[
            {"claimId":"c","decision":"support","attributionVerified":true,"reason":"Attributed directly"}]});
        assert!(check_review_claims(&review, &draft, &sources, &commission).is_ok());
        let mut invalid = review.clone();
        invalid["claimDecisions"][0]["attributionVerified"] = json!(false);
        assert!(check_review_claims(&invalid, &draft, &sources, &commission).is_err());
        invalid = review;
        invalid["claimDecisions"] = json!([]);
        assert!(check_review_claims(&invalid, &draft, &sources, &commission).is_err());
    }
}
