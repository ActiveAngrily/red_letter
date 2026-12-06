"""Activate staged editions at a UTC slot boundary and retry every 20 minutes."""

import argparse
import logging
import os
import time

import psycopg
from psycopg.rows import dict_row

from .app import LOCK_ID, Problem, activate_edition, latest_slot, now_utc
from .models import EditionInput

logger = logging.getLogger("red_letter.scheduler")
INTERVAL_SECONDS = 20 * 60


def activate_staged(dsn):
    with psycopg.connect(dsn, row_factory=dict_row, connect_timeout=5) as db:
        db.execute("SELECT pg_advisory_xact_lock(%s)", (LOCK_ID,))
        slot = latest_slot(now_utc())
        if db.execute("SELECT 1 FROM editions WHERE scheduled_at = %s", (slot,)).fetchone():
            return None
        staged = db.execute("SELECT content FROM staged_editions WHERE scheduled_at = %s", (slot,)).fetchone()
        if staged:
            return activate_edition(db, EditionInput.model_validate(staged["content"]))
        return None


def main():
    logging.basicConfig(level=logging.INFO, format="%(asctime)s %(levelname)s %(message)s")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--once", action="store_true")
    once = parser.parse_args().once
    dsn = os.environ["DATABASE_URL"]
    while True:
        try:
            result = activate_staged(dsn)
            if result:
                logger.info("Published edition %s", result["id"])
        except Problem as error:
            if once:
                raise SystemExit(error.payload["message"]) from None
            logger.warning("Edition held: %s", error.payload["message"])
        except psycopg.Error as error:
            if once:
                raise SystemExit(type(error).__name__) from None
            logger.warning("Database request failed (%s)", type(error).__name__)
        if once:
            return
        now = time.time()
        time.sleep(INTERVAL_SECONDS - now % INTERVAL_SECONDS)


if __name__ == "__main__":
    main()
