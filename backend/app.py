import logging
import os
from contextlib import asynccontextmanager, contextmanager
from datetime import datetime, timedelta, timezone
from typing import Annotated
from hmac import compare_digest

import psycopg
from fastapi import Depends, FastAPI, Response
from fastapi.exceptions import RequestValidationError
from fastapi.responses import JSONResponse
from fastapi.security import HTTPAuthorizationCredentials, HTTPBearer
from psycopg.rows import dict_row
from psycopg.types.json import Jsonb
from psycopg_pool import ConnectionPool, PoolTimeout

from .models import (
    Alias, Article, ArticleCard, ArticleDetail, Briefing, BriefingInput, Edition, EditionInput, EditionSection,
    Error, Id, LiveEvent, LiveInput, Receipt, SECTIONS, Withdrawal,
)

logger = logging.getLogger("red_letter")
bearer = HTTPBearer(auto_error=False)
POOL_ERRORS = (psycopg.Error, PoolTimeout)
LOCK_ID = 20541001


class Problem(Exception):
    def __init__(self, status, code, message, **details):
        self.status = status
        self.payload = {"code": code, "message": message, **details}


def latest_slot(now):
    now = now.astimezone(timezone.utc)
    return now.replace(
        hour=0 if now.hour < 12 else 12, minute=0, second=0, microsecond=0
    )


def now_utc():
    return datetime.now(timezone.utc)


def conflict(message):
    raise Problem(409, "conflict", message)


def missing():
    raise Problem(404, "not_found", "This resource does not exist.")


def card(article):
    return ArticleCard.model_validate({key: article[key] for key in ArticleCard.model_fields if key in article})


def load_articles(connection, ids):
    return {
        row["id"]: row["content"]
        for row in connection.execute(
            "SELECT id, content FROM articles WHERE id = ANY(%s) AND withdrawal IS NULL",
            (list(set(ids)),),
        )
    }


def require_articles(connection, ids):
    if set(load_articles(connection, ids)) != set(ids):
        conflict("Every referenced article must be publicly readable.")


def revision_replayed(row, payload):
    expected = 1 if row is None else row["revision"] + 1
    if row and payload["revision"] == row["revision"] and row["content"] == payload:
        return True
    if payload["revision"] != expected:
        conflict("Supply the next revision or replay the current identical revision.")
    return False


def write_version(connection, model, table):
    payload = model.model_dump(mode="json")
    # Only fixed table names supplied by the two routes below reach these queries.
    row = connection.execute(f"SELECT revision, content FROM {table} WHERE id = %s", (model.id,)).fetchone()
    if revision_replayed(row, payload):
        return True
    if model.updatedAt > now_utc():
        conflict("The update timestamp cannot be in the future.")
    if row:
        previous = row["content"]
        if model.publishedAt != datetime.fromisoformat(previous["publishedAt"]):
            conflict("The original publication time is immutable.")
        if model.updatedAt < datetime.fromisoformat(previous["updatedAt"]):
            conflict("The update timestamp cannot move backwards.")
        if table == "articles" and payload["corrections"][:len(previous["corrections"])] != previous["corrections"]:
            conflict("Existing correction notes must remain in the revision history.")
    connection.execute(
        f"""INSERT INTO {table} (id, revision, content) VALUES (%s, %s, %s)
            ON CONFLICT (id) DO UPDATE SET revision = EXCLUDED.revision, content = EXCLUDED.content""",
        (model.id, model.revision, Jsonb(payload)),
    )
    return False


def invalidate_briefing(connection, kind, identifier):
    connection.execute(
        """WITH affected AS (
               SELECT ARRAY(
                   SELECT item->>'id' FROM jsonb_array_elements(content->'items') AS item
                   WHERE item->'target' = %s AND NOT (item->>'id' = ANY(invalidated_ids))
               ) AS ids
               FROM briefing
           )
           UPDATE briefing
           SET invalidated_ids = invalidated_ids || affected.ids, changed_at = clock_timestamp()
           FROM affected WHERE cardinality(affected.ids) > 0""",
        (Jsonb({"kind": kind, "id": identifier}),),
    )


def activate_edition(db, data):
    identifier = data.id
    groups = data.model_dump(mode="json")["groupsBySection"]
    old = db.execute("SELECT * FROM editions WHERE id = %s", (identifier,)).fetchone()
    if old:
        if old["scheduled_at"] == data.scheduledAt and old["groups"] == groups:
            return {"id": identifier, "replayed": True}
        conflict("This edition identifier already represents another publication.")
    now = now_utc()
    if data.scheduledAt != latest_slot(now):
        conflict("Only the current 00:00 or 12:00 UTC slot can be published.")
    if db.execute("SELECT 1 FROM editions WHERE scheduled_at >= %s", (data.scheduledAt,)).fetchone():
        conflict("This slot or a newer slot already has an edition.")
    references = [item for section_groups in data.groupsBySection.values()
                  for group in section_groups for item in group.articleIds]
    articles = load_articles(db, references)
    if set(articles) != set(references):
        conflict("Every referenced article must be publicly readable.")
    for section, section_groups in groups.items():
        if section != "frontpage" and any(
            section not in articles[item]["sectionSlugs"]
            for group in section_groups for item in group["articleIds"]
        ):
            conflict(f"Article selection does not match the {section} section.")
    if any(datetime.fromisoformat(article["publishedAt"]) > data.scheduledAt
           for article in articles.values()):
        conflict("Edition stories must be published by the editorial cutoff.")
    db.execute("INSERT INTO editions VALUES (%s, %s, %s, %s)",
               (identifier, data.scheduledAt, now, Jsonb(groups)))
    return {"id": identifier, "replayed": False}

def create_app(mode="reader", dsn=None, token=None):
    if mode not in {"reader", "publisher"}:
        raise ValueError("Mode must be reader or publisher")

    @asynccontextmanager
    async def lifespan(app):
        database_url = dsn or os.environ["DATABASE_URL"]
        app.state.operator_token = token or os.environ.get("PUBLISHER_TOKEN", "")
        if mode == "publisher" and len(app.state.operator_token) < 32:
            raise RuntimeError("Publisher requires a token of at least 32 characters.")
        with ConnectionPool(
            database_url, min_size=0, max_size=8, timeout=3,
            kwargs={"row_factory": dict_row, "options": "-c statement_timeout=5000"},
        ) as pool:
            app.state.pool = pool
            yield

    app = FastAPI(
        title=f"Red Letter {mode} API", version="1.0.0", lifespan=lifespan,
        swagger_ui_oauth2_redirect_url=None,
    )

    @app.middleware("http")
    async def prevent_caching(request, call_next):
        response = await call_next(request)
        response.headers["Cache-Control"] = "no-store"
        return response

    @app.exception_handler(Problem)
    async def problem_response(_request, exc):
        headers = {"WWW-Authenticate": "Bearer"} if exc.status == 401 else {}
        if exc.status == 503:
            headers["Retry-After"] = "10"
        return JSONResponse(exc.payload, status_code=exc.status, headers=headers)

    @app.exception_handler(RequestValidationError)
    async def failed_validation(_request, _exc):
        return JSONResponse({"code": "invalid_request", "message": "Request does not match the API schema."}, 422)

    @app.exception_handler(psycopg.Error)
    @app.exception_handler(PoolTimeout)
    async def failed_database(_request, exc):
        logger.warning("Database request failed (%s)", type(exc).__name__)
        return await problem_response(None, Problem(503, "unavailable", "Publishing data is temporarily unavailable."))

    def authenticate(credentials: Annotated[HTTPAuthorizationCredentials | None, Depends(bearer)]):
        if credentials is None or not compare_digest(
            credentials.credentials.encode(), app.state.operator_token.encode()
        ):
            raise Problem(401, "unauthorized", "A valid publisher token is required.")

    def read_db():
        with app.state.pool.connection() as connection:
            connection.execute("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
            yield connection

    def write_db(_auth: Annotated[None, Depends(authenticate)]):
        with app.state.pool.connection() as connection:
            # A single publication lock keeps reference checks and writes atomic across publisher replicas.
            connection.execute("SELECT pg_advisory_xact_lock(%s)", (LOCK_ID,))
            yield connection

    # Commit or roll back before the HTTP response is sent. FastAPI's yield
    # lifetime is version-dependent, so write routes explicitly scope the context.
    writing = contextmanager(write_db)

    errors = {422: {"model": Error}, 503: {"model": Error}}
    public_errors = {404: {"model": Error}, **errors}
    write_errors = {401: {"model": Error}, 409: {"model": Error}, **public_errors}

    @app.get("/health")
    def health():
        return {"status": "ok"}

    @app.get("/ready", responses={503: {"model": Error}})
    def ready(db: Annotated[psycopg.Connection, Depends(read_db)]):
        db.execute("SELECT id FROM editions LIMIT 1")
        return {"status": "ready"}

    if mode == "reader":
        def current_edition(db, section=None):
            row = db.execute("SELECT * FROM editions ORDER BY scheduled_at DESC LIMIT 1").fetchone()
            if row is None:
                raise Problem(503, "edition_unavailable", "The first complete edition has not published.")
            source_groups = row["groups"] if section is None else {section: row["groups"][section]}
            articles = load_articles(db, [
                identifier for groups in source_groups.values() for group in groups for identifier in group["articleIds"]
            ])
            grouped = {}
            for key, groups in source_groups.items():
                grouped[key] = []
                for group in groups:
                    cards = [card(articles[identifier]) for identifier in group["articleIds"] if identifier in articles]
                    if cards:
                        grouped[key].append({"id": group["id"], "heading": group["heading"], "articles": cards})
            metadata = {
                "id": row["id"], "scheduledAt": row["scheduled_at"], "publishedAt": row["published_at"],
                "isDelayed": row["scheduled_at"] < latest_slot(now_utc()),
            }
            return metadata, grouped

        @app.get("/v1/editions/current", response_model=Edition, responses=public_errors)
        def edition(db: Annotated[psycopg.Connection, Depends(read_db)]):
            metadata, grouped = current_edition(db)
            return {**metadata, "groupsBySection": grouped}

        @app.get("/v1/sections/{section}", response_model=EditionSection, responses=public_errors)
        def section_view(section: str, db: Annotated[psycopg.Connection, Depends(read_db)]):
            if section not in SECTIONS[1:]:
                missing()
            metadata, grouped = current_edition(db, section)
            return {**metadata, "section": section, "groups": grouped[section]}

        @app.get("/v1/articles/{identifier}", response_model=ArticleDetail,
                 responses={410: {"model": Error}, **public_errors})
        def article(identifier: Id, db: Annotated[psycopg.Connection, Depends(read_db)]):
            row = db.execute(
                """SELECT content, withdrawal FROM articles
                   WHERE id = %s OR id = (SELECT article_id FROM article_aliases WHERE alias = %s)
                   ORDER BY (id = %s) DESC LIMIT 1""",
                (identifier, identifier, identifier),
            ).fetchone()
            if row is None:
                missing()
            if row["withdrawal"]:
                raise Problem(410, "withdrawn", "This article has been withdrawn.", withdrawal=row["withdrawal"])
            payload = row["content"]
            event = db.execute(
                """SELECT id FROM live_events WHERE content->'relatedArticleIds' @> %s
                   ORDER BY (content->>'updatedAt')::timestamptz DESC, id LIMIT 1""",
                (Jsonb([payload["id"]]),),
            ).fetchone()
            return {**payload, "relatedLiveId": event["id"] if event else None}

        @app.get("/v1/live/{identifier}", response_model=LiveEvent, responses=public_errors)
        def live(identifier: Id, db: Annotated[psycopg.Connection, Depends(read_db)]):
            row = db.execute("SELECT content FROM live_events WHERE id = %s", (identifier,)).fetchone()
            if row is None:
                missing()
            payload = row["content"]
            identifiers = payload.pop("relatedArticleIds")
            articles = load_articles(db, identifiers)
            payload["relatedArticles"] = [card(articles[item]) for item in identifiers if item in articles]
            timestamp = lambda item: datetime.fromisoformat(item["publishedAt"])
            payload["updates"].sort(key=lambda item: (-timestamp(item).timestamp(), item["id"]))
            if now_utc() - datetime.fromisoformat(payload["updatedAt"]) >= timedelta(hours=24):
                payload["status"] = "ended"
            return payload

        @app.get("/v1/catch-up", response_model=Briefing, responses={204: {"description": "No briefing"}, **errors})
        def catch_up(db: Annotated[psycopg.Connection, Depends(read_db)]):
            row = db.execute("SELECT content, invalidated_ids, changed_at FROM briefing").fetchone()
            if not row:
                return Response(status_code=204)
            content = row["content"]
            excluded = set(row["invalidated_ids"])
            items = [item for item in content["items"] if item["id"] not in excluded]
            if not items:
                return Response(status_code=204)
            return {"id": content["id"], "updatedAt": row["changed_at"], "items": items}

    if mode == "publisher":
        @app.put("/v1/publish/articles/{identifier}", response_model=Receipt, responses=write_errors)
        def publish_article(identifier: Id, data: Article, auth: Annotated[None, Depends(authenticate)]):
            if identifier != data.id:
                conflict("Path and payload identifiers must match.")
            with writing(auth) as db:
                if db.execute("SELECT 1 FROM article_aliases WHERE alias = %s", (identifier,)).fetchone():
                    conflict("This identifier is reserved as an article alias.")
                old = db.execute("SELECT withdrawal FROM articles WHERE id = %s", (identifier,)).fetchone()
                if old and old["withdrawal"]:
                    conflict("A withdrawn article cannot be republished under its original identifier.")
                replayed = write_version(db, data, "articles")
                if not replayed:
                    db.execute("INSERT INTO article_revisions VALUES (%s, %s, %s)",
                               (identifier, data.revision, Jsonb(data.model_dump(mode="json"))))
                    invalidate_briefing(db, "article", identifier)
                return {"id": identifier, "revision": data.revision, "replayed": replayed}

        @app.put("/v1/publish/article-aliases/{identifier}", response_model=Receipt, responses=write_errors)
        def publish_alias(identifier: Id, data: Alias, auth: Annotated[None, Depends(authenticate)]):
            with writing(auth) as db:
                if db.execute("SELECT 1 FROM articles WHERE id = %s", (identifier,)).fetchone():
                    conflict("An alias cannot reuse a canonical article identifier.")
                if not db.execute("SELECT 1 FROM articles WHERE id = %s", (data.articleId,)).fetchone():
                    missing()
                alias = db.execute("SELECT article_id FROM article_aliases WHERE alias = %s", (identifier,)).fetchone()
                if alias and alias["article_id"] != data.articleId:
                    conflict("An existing alias cannot point to a different article.")
                if not alias:
                    db.execute("INSERT INTO article_aliases VALUES (%s, %s)", (identifier, data.articleId))
                return {"id": identifier, "replayed": alias is not None}

        @app.put("/v1/publish/articles/{identifier}/withdrawal", response_model=Receipt, responses=write_errors)
        def withdraw(identifier: Id, data: Withdrawal, auth: Annotated[None, Depends(authenticate)]):
            with writing(auth) as db:
                row = db.execute("SELECT * FROM articles WHERE id = %s", (identifier,)).fetchone()
                if row is None:
                    missing()
                if row["withdrawal"]:
                    if row["revision"] == data.revision and row["withdrawal"]["notice"] == data.notice:
                        return {"id": identifier, "revision": data.revision, "replayed": True}
                    conflict("This article already has a withdrawal.")
                if row["revision"] + 1 != data.revision:
                    conflict("Withdrawal requires the next article revision.")
                notice = {"headline": row["content"]["headline"], "withdrawnAt": now_utc().isoformat(),
                          "notice": data.notice}
                db.execute("UPDATE articles SET revision = %s, withdrawal = %s WHERE id = %s",
                           (data.revision, Jsonb(notice), identifier))
                db.execute("INSERT INTO article_revisions VALUES (%s, %s, %s)",
                           (identifier, data.revision, Jsonb(notice)))
                invalidate_briefing(db, "article", identifier)
                return {"id": identifier, "revision": data.revision, "replayed": False}

        @app.put("/v1/publish/editions/{identifier}", response_model=Receipt, responses=write_errors)
        def publish_edition(identifier: Id, data: EditionInput, auth: Annotated[None, Depends(authenticate)]):
            if identifier != data.id:
                conflict("Path and payload identifiers must match.")
            with writing(auth) as db:
                return activate_edition(db, data)

        @app.put("/v1/stage/editions/{identifier}", response_model=Receipt, responses=write_errors)
        def stage_edition(identifier: Id, data: EditionInput, auth: Annotated[None, Depends(authenticate)]):
            if identifier != data.id:
                conflict("Path and payload identifiers must match.")
            with writing(auth) as db:
                now = now_utc()
                slot = latest_slot(now)
                if data.scheduledAt not in {slot, slot + timedelta(hours=12)}:
                    conflict("Stage an edition for the current or next UTC slot.")
                if db.execute("SELECT 1 FROM editions WHERE scheduled_at = %s", (data.scheduledAt,)).fetchone():
                    conflict("This slot already has a published edition.")
                payload = data.model_dump(mode="json")
                prior = db.execute("SELECT content FROM staged_editions WHERE scheduled_at = %s",
                                   (data.scheduledAt,)).fetchone()
                replayed = prior is not None and prior["content"] == payload
                if not replayed:
                    db.execute(
                        """INSERT INTO staged_editions VALUES (%s, %s)
                           ON CONFLICT (scheduled_at) DO UPDATE SET content = EXCLUDED.content""",
                        (data.scheduledAt, Jsonb(payload)),
                    )
                return {"id": identifier, "replayed": replayed}

        @app.put("/v1/publish/live/{identifier}", response_model=Receipt, responses=write_errors)
        def publish_live(identifier: Id, data: LiveInput, auth: Annotated[None, Depends(authenticate)]):
            if identifier != data.id:
                conflict("Path and payload identifiers must match.")
            with writing(auth) as db:
                prior = db.execute("SELECT content FROM live_events WHERE id = %s", (identifier,)).fetchone()
                replayed = write_version(db, data, "live_events")
                if not replayed:
                    previous = prior["content"] if prior else {}
                    existing_ids = set(previous.get("relatedArticleIds", []))
                    require_articles(db, [item for item in data.relatedArticleIds if item not in existing_ids])
                    if previous:
                        last_update = datetime.fromisoformat(previous["updatedAt"])
                        was_ended = previous["status"] == "ended" or now_utc() - last_update >= timedelta(hours=24)
                        if was_ended and data.status == "active" and (
                            data.updatedAt <= last_update or now_utc() - data.updatedAt >= timedelta(hours=24)
                        ):
                            conflict("Reopening requires a new substantive update within 24 hours.")
                    timestamps = {item.id: item.publishedAt for item in data.updates}
                    if any(timestamps.get(item["id"]) != datetime.fromisoformat(item["publishedAt"])
                           for item in previous.get("updates", [])):
                        conflict("Keep previously published live entries and their original timestamps.")
                    db.execute("INSERT INTO live_revisions VALUES (%s, %s, %s)",
                               (identifier, data.revision, Jsonb(data.model_dump(mode="json"))))
                    invalidate_briefing(db, "live", identifier)
                return {"id": identifier, "revision": data.revision, "replayed": replayed}

        @app.put("/v1/publish/catch-up", response_model=Receipt, responses=write_errors)
        def publish_briefing(data: BriefingInput, auth: Annotated[None, Depends(authenticate)]):
            with writing(auth) as db:
                payload = data.model_dump(mode="json")
                row = db.execute("SELECT * FROM briefing").fetchone()
                if row and row["id"] != data.id:
                    conflict("Reuse the current briefing identifier.")
                replayed = revision_replayed(row, payload)
                if not replayed:
                    if data.updatedAt > now_utc() or (
                        row and data.updatedAt < datetime.fromisoformat(row["content"]["updatedAt"])
                    ):
                        conflict("The briefing timestamp must be current or advance a prior timestamp.")
                    if row:
                        prior_timestamp = datetime.fromisoformat(row["content"]["updatedAt"])
                        visible = [item for item in row["content"]["items"] if item["id"] not in row["invalidated_ids"]]
                        changed = visible != payload["items"]
                        if changed != (data.updatedAt > prior_timestamp):
                            conflict("Advance the briefing timestamp only when the displayed items change.")
                    targets = [item.target for item in data.items if item.target]
                    require_articles(db, [item.id for item in targets if item.kind == "article"])
                    lives = {item.id for item in targets if item.kind == "live"}
                    found = db.execute("SELECT id FROM live_events WHERE id = ANY(%s)", (list(lives),))
                    if {item["id"] for item in found} != lives:
                        conflict("Each linked live event must exist.")
                    db.execute(
                        """INSERT INTO briefing (id, revision, content, changed_at) VALUES (%s, %s, %s, %s)
                           ON CONFLICT (singleton) DO UPDATE SET revision = EXCLUDED.revision,
                           content = EXCLUDED.content, invalidated_ids = ARRAY[]::text[],
                           changed_at = GREATEST(briefing.changed_at, EXCLUDED.changed_at)""",
                        (data.id, data.revision, Jsonb(payload), data.updatedAt),
                    )
                return {"id": data.id, "revision": data.revision, "replayed": replayed}

    return app


def reader_app():
    return create_app("reader")


def publisher_app():
    return create_app("publisher")
