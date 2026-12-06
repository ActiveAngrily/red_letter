"""Generate local-only credentials without overwriting an existing configuration."""

import os
import secrets
from pathlib import Path

KEYS = (
    "POSTGRES_PASSWORD", "DB_OWNER_PASSWORD", "DB_READER_PASSWORD",
    "DB_PUBLISHER_PASSWORD", "PUBLISHER_TOKEN",
)


def main():
    path = Path(".env")
    try:
        with os.fdopen(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w") as env:
            for key in KEYS:
                env.write(f"{key}={secrets.token_hex(32)}\n")
    except FileExistsError:
        print("Using the existing .env.")
    else:
        print("Generated local credentials in .env.")


if __name__ == "__main__":
    main()
