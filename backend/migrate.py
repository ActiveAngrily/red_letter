import os
from pathlib import Path

import psycopg
from psycopg import sql

from .app import LOCK_ID


def migrate():
    with psycopg.connect(os.environ["DATABASE_URL"]) as db:
        db.execute("SELECT pg_advisory_xact_lock(%s)", (LOCK_ID,))
        db.execute("CREATE TABLE IF NOT EXISTS schema_migrations (name text PRIMARY KEY)")
        applied = {row[0] for row in db.execute("SELECT name FROM schema_migrations")}
        for file in sorted(Path(__file__).with_name("migrations").glob("*.sql")):
            if file.name not in applied:
                db.execute(file.read_text())
                db.execute("INSERT INTO schema_migrations VALUES (%s)", (file.name,))
        for grants, role in [
            ("SELECT", os.getenv("READER_ROLE", "red_letter_reader")),
            ("SELECT, INSERT, UPDATE", os.getenv("PUBLISHER_ROLE", "red_letter_publisher")),
        ]:
            db.execute(sql.SQL("""
                GRANT {} ON articles, editions, live_events, briefing, article_aliases TO {}
            """).format(sql.SQL(grants), sql.Identifier(role)))
        db.execute(sql.SQL(
            "GRANT SELECT, INSERT, UPDATE ON staged_editions TO {}"
        ).format(sql.Identifier(os.getenv("PUBLISHER_ROLE", "red_letter_publisher"))))
        db.execute(sql.SQL("GRANT INSERT ON article_revisions, live_revisions TO {}").format(
            sql.Identifier(os.getenv("PUBLISHER_ROLE", "red_letter_publisher"))
        ))


if __name__ == "__main__":
    migrate()
