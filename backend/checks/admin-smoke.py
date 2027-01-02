#!/usr/bin/env python3
"""Exercise the SSH protocol and live-configuration migration on a disposable DB."""
import json
import pathlib
import subprocess
import time
import uuid

ROOT = pathlib.Path(__file__).resolve().parents[2]
IMAGE = "red-letter-admin-tests:local"
NAME = "red-letter-admin-check-" + uuid.uuid4().hex[:10]
DB = NAME + "-db"
OWNER = "postgresql://red_letter_owner:owner-test-password@" + DB + "/red_letter"
PUBLISHER = (
    "postgresql://red_letter_publisher:publisher-test-password@" + DB + "/red_letter"
)
READER = "postgresql://red_letter_reader:reader-test-password@" + DB + "/red_letter"


def docker(*args, input=None):
    result = subprocess.run(["docker", *args], input=input, text=True, capture_output=True)
    if result.returncode:
        raise subprocess.CalledProcessError(result.returncode, args, result.stdout, result.stderr)
    return result.stdout


def run_binary(command, url=OWNER, request=None, restricted=False, extra=()):
    args = [
        "run",
        "--rm",
        "-i",
        "--network",
        NAME,
        "-e",
        "DATABASE_URL=" + url,
        "-e",
        "RED_LETTER_FEED_REGISTRY=/feeds.json",
        "-e",
        "RED_LETTER_ADMIN_ACTOR=smoke-test",
        "-e",
        "RED_LETTER_ADMIN_REQUIRE_TOKEN=" + str(int(restricted)),
        "-e",
        "RED_LETTER_NEWSROOM_MODE=shadow",
        "-v",
        str(ROOT / "backend/config/feeds/production.json") + ":/feeds.json:ro",
        *extra,
        IMAGE,
        "/red-letter",
        command,
    ]
    return docker(*args, input=json.dumps(request) if request is not None else None)


def call(action, expected=True, token=None, **fields):
    response = json.loads(
        run_binary(
            "admin-api",
            request={"action": action, "token": token, **fields},
            restricted=token is not None,
        )
    )
    assert response.get("ok") is expected, (action, response)
    return response.get("data")


def test_evidence_recovery():
    def sql(query):
        return docker("exec", DB, "psql", "-U", "postgres", "-d", "red_letter",
                      "-v", "ON_ERROR_STOP=1", "-At", "-c", query).strip()

    # Held stories exercise stale and current extractors, shared ownership,
    # overlapping coverage, an expired assignment and edition capacity.
    sql("""
        DO $$
        DECLARE
            i integer;
            suffix text;
            story_headline text;
            cutoff timestamptz := date_trunc('day', now()) +
                CASE WHEN extract(hour from now())<12 THEN interval '12 hours' ELSE interval '1 day' END;
        BEGIN
            FOR i IN 1..6 LOOP
                suffix := 'recovery-'||i;
                story_headline := 'Fixture evidence for event '||CASE WHEN i=4 THEN '1' ELSE i::text END;
                INSERT INTO feed_reports(id,url,source_id,publisher,headline,summary,section,independence_group)
                VALUES
                  (suffix||'-ht','https://www.hindustantimes.com/'||suffix,
                   'hindustantimes-india','Hindustan Times',story_headline,
                   'The first publisher reported the event and provided its own supporting details.',
                   'india','ht-media'),
                  (suffix||'-guardian','https://www.theguardian.com/'||suffix,
                   'guardian-world','The Guardian',story_headline,
                   'The second publisher independently reported a separate detail about the same event.',
                   'world',CASE WHEN i=2 THEN 'ht-media' ELSE 'guardian' END);
                INSERT INTO source_snapshots(id,report_id,source_id,publisher,requested_url,canonical_url,
                    fetched_url,title,retrieval_method,extraction_version,http_metadata,blocks,
                    body_hash,version_hash,report_metadata_hash,policy_version,
                    body_model_allowed,article_evidence_allowed,completeness)
                SELECT 'ss-'||id,id,source_id,publisher,url,url,url,feed_reports.headline,'publisher_feed',
                    CASE WHEN i=3 AND source_id='hindustantimes-india' THEN 'reader-dom-4' ELSE 'reader-dom-2' END,
                    '{"pageUnavailable":"incomplete"}','[]','body','version','metadata','policy',true,true,'complete'
                FROM feed_reports WHERE id IN (suffix||'-ht',suffix||'-guardian');
                INSERT INTO discovery_clusters(id,anchor_report_id,last_activity_at,headline,section)
                VALUES(suffix,suffix||'-ht',now(),story_headline,'india');
                INSERT INTO discovery_cluster_snapshots(id,cluster_id,version,fingerprint,headline,section,
                    last_activity_at,publisher_count,independent_count,possible_duplicates)
                VALUES('snap-'||suffix,suffix,1,suffix,story_headline,'india',now(),2,2,false);
                INSERT INTO newsroom_assignments(id,article_id,cluster_id,angle_key,current_version)
                VALUES('assign-'||suffix,'article-'||suffix,suffix,'primary',1);
                INSERT INTO newsroom_assignment_versions(assignment_id,version,cluster_snapshot_id,edition_slot,
                    deadline,kind,priority,sections,commission,status)
                SELECT 'assign-'||suffix,1,'snap-'||suffix,cutoff,
                    CASE WHEN i=5 THEN now()-interval '1 minute' ELSE cutoff END,
                    'news',101-i,ARRAY['india'],
                    jsonb_build_object('headline',story_headline,'kind','news','reports',
                       jsonb_agg(jsonb_build_object('id',id,'sourceId',source_id,'publisher',publisher,
                           'headline',feed_reports.headline,'summary',summary,'url',url,
                           'discoveredAt',discovered_at,'publishedAt',NULL::timestamptz,'independenceGroup',independence_group))),
                    'held' FROM feed_reports WHERE id IN(suffix||'-ht',suffix||'-guardian');
                INSERT INTO newsroom_assignment_sources(assignment_id,version,report_id,position,selected,snapshot_id,outcome)
                VALUES ('assign-'||suffix,1,suffix||'-ht',0,true,'ss-'||suffix||'-ht','usable'),
                       ('assign-'||suffix,1,suffix||'-guardian',1,true,'ss-'||suffix||'-guardian','usable');
                INSERT INTO newsroom_jobs(key,kind,assignment_id,version,state,priority,attempts,failure_count,reason)
                VALUES('writer:'||suffix,'writer','assign-'||suffix,1,'held',101-i,5,5,
                       'Insufficient independent retrieved sources');
            END LOOP;
        END $$;
    """)
    # No current cluster pointers exist, so there is no external model request.
    call("setting_set", key="RED_LETTER_MODEL_PROFILE", value="gemini-free")
    call("setting_set", key="RED_LETTER_EDITOR_TARGET", value=1)
    run_binary("newsroom-editor")
    assert sql("SELECT key FROM newsroom_jobs WHERE state='pending'") == "writer:recovery-1"
    assert sql("SELECT attempts||':'||failure_count FROM newsroom_jobs WHERE key='writer:recovery-1'") == "0:0"
    assert sql("SELECT status FROM newsroom_assignment_versions WHERE assignment_id='assign-recovery-1'") == "commissioned"
    call("setting_set", key="RED_LETTER_EDITOR_TARGET", value=10)
    run_binary("newsroom-editor")
    assert sql("SELECT key FROM newsroom_jobs WHERE state='pending' ORDER BY key") == "writer:recovery-1\nwriter:recovery-6"
    assert call("analytics_dump", hours=1)["evidenceRecoveries"] == 2
    # A subsequent failure cannot retry the same extractor and assignment version.
    sql("""UPDATE newsroom_jobs SET state='held',reason='Insufficient independent retrieved sources'
           WHERE key IN ('writer:recovery-1','writer:recovery-6');
           UPDATE newsroom_assignment_versions SET status='held' WHERE assignment_id IN ('assign-recovery-1','assign-recovery-6');
           UPDATE newsroom_assignment_versions SET deadline=now()-interval '1 minute'
           WHERE assignment_id='assign-recovery-4';""")
    run_binary("newsroom-editor")
    assert sql("SELECT count(*) FROM newsroom_jobs WHERE state='pending'") == "0"
    assert call("analytics_dump", hours=1)["evidenceRecoveries"] == 2


def main():
    docker("network", "create", NAME)
    try:
        docker(
            "run",
            "-d",
            "--name",
            DB,
            "--network",
            NAME,
            "-e",
            "POSTGRES_PASSWORD=postgres-test-password",
            "-e",
            "POSTGRES_DB=red_letter",
            "pgvector/pgvector:pg17",
        )
        for _ in range(40):
            try:
                docker("exec", DB, "pg_isready", "-h", "127.0.0.1", "-U", "postgres", "-d", "red_letter")
                break
            except subprocess.CalledProcessError:
                time.sleep(0.5)
        else:
            raise RuntimeError("Database failed to start")
        run_binary(
            "migrate",
            extra=(
                "-e",
                "BOOTSTRAP_DATABASE_URL=postgresql://postgres:postgres-test-password@"
                + DB
                + "/red_letter",
                "-e",
                "DB_OWNER_PASSWORD=owner-test-password",
                "-e",
                "DB_READER_PASSWORD=reader-test-password",
                "-e",
                "DB_PUBLISHER_PASSWORD=publisher-test-password",
            ),
        )
        overview = call("overview")["feeds"]
        registry = json.loads((ROOT / "backend/config/feeds/production.json").read_text())
        registered = len(registry)
        full_evidence = {
            entry["id"] for entry in registry
            if all(entry.get(key) is True for key in (
                "body_retrieval_allowed", "body_model_allowed", "article_evidence_allowed"
            ))
        }
        brief_only = {
            entry["id"] for entry in registry
            if entry.get("feed_brief_allowed") is True and entry["id"] not in full_evidence
        }
        assert overview["registered"] == registered
        assert overview["fullEvidence"] == len(full_evidence)
        assert overview["briefOnly"] == len(brief_only)
        assert overview["ownerApproved"] == sum(
            entry.get("permission_basis") == "owner_confirmed" for entry in registry
        )
        assert overview["discoveryOnly"] == registered - len(full_evidence) - len(brief_only)
        assert "inverted pyramid" in next(
            x for x in call("settings") if x["key"] == "RED_LETTER_WRITER_INSTRUCTIONS"
        )["systemPrompt"]
        assert call("whoami")["role"] == "administrator"
        original = call("feeds")[0]
        entry = {
            k: v
            for k, v in original.items()
            if k not in ("enabled", "health", "override")
        }
        entry["poll_minutes"] = 90
        assert call("feed_save", id=entry["id"], entry=entry, enabled=True)["saved"]
        assert call("feed_disable", id=entry["id"])["active"] == registered - 1
        assert call("feed_enable", id=entry["id"])["active"] == registered
        assert call("feed_reset", id=entry["id"])["saved"]
        new = {
            "id": "admin-smoke-feed",
            "publisher": "Smoke test",
            "section": "world",
            "url": "https://example.com/rss",
            "poll_minutes": 60,
            "embedding_allowed": False,
        }
        assert (
            call("feed_save", id=new["id"], entry=new, enabled=False)["active"] == registered
        )
        assert call("feed_reset", id=new["id"])["active"] == registered
        call("setting_set", key="RED_LETTER_EDITOR_TARGET", value=75)
        assert (
            next(x for x in call("settings") if x["key"] == "RED_LETTER_EDITOR_TARGET")[
                "value"
            ]
            == 75
        )
        call("setting_set", key="RED_LETTER_EDITOR_TARGET", value=0, expected=False)
        call("setting_reset", key="RED_LETTER_EDITOR_TARGET")
        call("setting_set", key="custom.style", value={"format": "test"})
        # Unverified credentials cannot be saved through the generic settings API.
        call("setting_set", key="RED_LETTER_WRITER_KEY", value="fixture-only", expected=False)
        call("setting_set", key="RED_LETTER_GEMINI_KEY", value="fixture-only", expected=False)
        call("table", table="admin_secrets", expected=False)
        # Seed an isolated fixture directly. Provider verification is intentionally
        # not invoked with fake credentials or billed external requests in CI.
        docker("exec", DB, "psql", "-U", "postgres", "-d", "red_letter", "-v", "ON_ERROR_STOP=1", "-c",
               "INSERT INTO admin_secrets(key,value,origin,verified_at) VALUES "
               "('RED_LETTER_OPENROUTER_KEY','fixture-openrouter-secret','https://openrouter.ai',now()),"
               "('RED_LETTER_GEMINI_KEY','fixture-gemini-secret','https://generativelanguage.googleapis.com',now())")
        for output in (call("settings"), call("table", table="admin_audit")):
            assert "fixture-openrouter-secret" not in json.dumps(output)
            assert "fixture-gemini-secret" not in json.dumps(output)
        call("openrouter_configure", key="too-short", expected=False)
        call("gemini_configure", key="too-short", expected=False)
        call("setting_set", key="RED_LETTER_MODEL_PROFILE", value="gemini-free")
        call("setting_set", key="RED_LETTER_MODEL_PAUSED", value=True)
        call("gemini_configure", key="too-short", expected=False)
        # Verify the exported diagnostics are useful with populated history and
        # carry no request body, custom model identifier or secret-store value.
        docker("exec", DB, "psql", "-U", "postgres", "-d", "red_letter", "-v", "ON_ERROR_STOP=1", "-c",
               """INSERT INTO ops_model_deferrals(role,model,reason_code,retry_seconds)
                  VALUES('editor','gemini-3.8-flash','daily_limit',120);
                  INSERT INTO newsroom_model_calls(role,lineage,input,elapsed_ms,lifecycle,error)
                  VALUES('writer','{"model":"fixture-private-model"}','{"secret":"fixture-diagnostics-canary"}',
                         5,'failed','fixture-diagnostics-canary');
                  INSERT INTO newsroom_edition_plans(slot,id,state,detail)
                  VALUES(now()+interval '1 hour','fixture-plan','held',
                    '{"capacity":{"requested":100,"approvedNew":2,"shortfall":98,"private":"fixture-diagnostics-canary"},"missingSections":["india"]}');
                  INSERT INTO articles(id,revision,content) VALUES('fixture-article',1,'{}');
                  INSERT INTO editions(id,scheduled_at,published_at,groups)
                  VALUES('fixture-edition',now()-interval '5 minutes',now()-interval '1 minute',
                    '{"frontpage":[{"articleIds":["fixture-article","fixture-unavailable"]}],"world":[{"articleIds":["fixture-article"]}]}');
                  INSERT INTO feed_health(source_id,attempted_at,report_count,new_count,state,error_code)
                  SELECT 'fixture-code-'||code,now(),0,0,'error',code FROM unnest(ARRAY[
                      'timeout','http_5xx','http_4xx','http_error','redirect','request_error',
                      'oversized','invalid_xml','invalid_feed','source_error','http_429',
                      'host_backoff','dns_timeout','unsafe_address']) AS classes(code);
                  INSERT INTO feed_poll_jobs(source_id,feed_url,due_at)
                  VALUES('fixture-feed-claim','https://example.test/rss',now());
                  INSERT INTO feed_poll_attempts(source_id,lease_token,scheduled_at,started_at,finished_at,outcome,reason_code)
                  VALUES('fixture-feed-claim','fixture-lease',now()-interval '73 minutes',now()-interval '72 minutes',
                         now()-interval '1 minute','expired','lease_expired');
                  INSERT INTO ops_stage_runs(stage,trigger,started_at,finished_at,outcome,reason_code,counters)
                  VALUES('poll','scheduled',now()-interval '2 minutes',now()-interval '1 minute','failed','poll_failed',
                         '{"operationalFailures":4}');""")
        for hours, buckets in ((1, 1), (168, 168), (720, 30)):
            report = call("analytics_dump", hours=hours)
            assert report["complete"] and report["windowHours"] == hours
            assert len(report["timeline"]) == buckets
            assert report["feedHealth"]["registered"] == registered
            assert isinstance(report["evidenceHolds"], list)
            assert isinstance(report["publisherPages"], list)
            assert report["evidenceRecoveries"] == 0
            assert report["feedHealth"]["hostBackoff"] == 0
            assert report["paused"]["MODEL"] is True
            assert report["modelDeferrals"][0]["reason_code"] == "daily_limit"
            assert sum(bucket["counts"].get("model_deferrals", 0) for bucket in report["timeline"]) == 1
            assert report["recentPlans"][0]["capacity"] == {"requested": 100, "approvedNew": 2, "shortfall": 98}
            assert report["recentPublications"][0]["referenced_articles"] == 2
            assert report["recentPublications"][0]["currently_available"] == 1
            assert report["feedClaims"][0]["outcome"] == "expired" and report["feedClaims"][0]["attempts"] == 1
            assert sum(bucket["counts"].get("expired_feed_claims", 0) for bucket in report["timeline"]) == 1
            assert "expired_feed_claims_seen" in report["issues"]
            assert report["recentStageProblems"][0]["operational_failures"] == 4
            assert report["database"]["invalid_indexes"] == 0
            assert all(canary not in json.dumps(report) for canary in (
                "fixture-diagnostics-canary", "fixture-private-model", "fixture-gemini-secret",
            ))
        call("analytics_dump", hours=721, expected=False)
        assert next(x for x in call("settings") if x["key"] == "RED_LETTER_MODEL_PROFILE")["value"] == "gemini-free"
        assert next(x for x in call("settings") if x["key"] == "RED_LETTER_MODEL_PAUSED")["value"] is True
        call("setting_set", key="RED_LETTER_GEMINI_DAILY_CALLS", value=481, expected=False)
        call("setting_set", key="RED_LETTER_GEMINI_DAILY_CALLS", value=240)
        call("setting_reset", key="RED_LETTER_GEMINI_DAILY_CALLS")
        call("setting_reset", key="RED_LETTER_GEMINI_KEY")
        call("setting_reset", key="RED_LETTER_OPENROUTER_KEY", expected=False)
        assert docker("exec", DB, "psql", "-U", "postgres", "-d", "red_letter", "-At", "-c",
                      "SELECT count(*) FROM admin_secrets WHERE value = '' AND key = "
                      "'RED_LETTER_GEMINI_KEY'").strip() == "1"
        call("setting_reset", key="RED_LETTER_MODEL_PROFILE")
        call("setting_reset", key="RED_LETTER_MODEL_PAUSED")
        call("setting_reset", key="RED_LETTER_LAYOUT_STRATEGY")
        viewer = call("token_create", label="Smoke viewer", role="viewer", hours=1)
        assert call("whoami", token=viewer["token"])["role"] == "viewer"
        call(
            "setting_set",
            token=viewer["token"],
            key="RED_LETTER_EDITOR_TARGET",
            value=25,
            expected=False,
        )
        call("feed_disable", token=viewer["token"], id=entry["id"], expected=False)
        call("sql", token=viewer["token"], query="SELECT 1", expected=False)
        call("token_revoke", id=viewer["id"])
        call("whoami", token=viewer["token"], expected=False)
        editor = call("token_create", label="Smoke editor", role="editor", hours=1)
        call("feed_disable", token=editor["token"], id=entry["id"])
        call("feed_reset", token=editor["token"], id=entry["id"])
        call(
            "setting_set",
            token=editor["token"],
            key="RED_LETTER_EDITOR_TARGET",
            value=25,
            expected=False,
        )
        assert call("sql", query="SELECT count(*) AS total FROM feed_reports")[
            "rows"
        ] == [{"total": 0}]
        call("sql", query="DELETE FROM feed_reports", expected=False)
        call("setting_set", key="RED_LETTER_MODEL_PAUSED", value=True)
        # Publisher role must see database runtime settings, and reader must be unable to see secrets.
        assert (
            json.loads(run_binary("newsroom-cluster", url=PUBLISHER))["state"]
            == "paused"
        )
        check = subprocess.run(
            [
                "docker",
                "exec",
                "-e",
                "PGPASSWORD=reader-test-password",
                DB,
                "psql",
                "-h",
                "127.0.0.1",
                "-U",
                "red_letter_reader",
                "-d",
                "red_letter",
                "-c",
                "SELECT value FROM admin_secrets",
            ],
            text=True,
            capture_output=True,
        )
        assert (
            check.returncode != 0 and "permission denied" in check.stderr
        ), check.stderr
        test_evidence_recovery()
        print(
            "Administration integration passed: migration, feed edits, configuration, credentials, token permissions, audit, worker runtime override and evidence recovery"
        )
    finally:
        docker("rm", "-f", DB)
        docker("network", "rm", NAME)


if __name__ == "__main__":
    try:
        main()
    except subprocess.CalledProcessError as error:
        print(error.stderr)
        raise
