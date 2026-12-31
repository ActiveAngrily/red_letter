# Production deployment

Pushes to `prod` run backend and frontend checks, build one application image,
and publish a versioned GitHub release after the checks pass. The Azure host
checks public release metadata every five minutes, verifies asset digests,
loads the image, and activates it with Docker Compose. Pull requests only run
checks. The host needs no GitHub token and accepts no inbound deployment
connection.

The application uses one container for PostgreSQL, the reader, publisher,
newsroom worker, scheduler, and frontend. Docker volumes hold PostgreSQL data
and media. Caddy runs as a host service and proxies to the application on the
loopback interface. The `redletter.page` site obtains its HTTPS certificate
after DNS resolves to the Azure public IP.

## Host setup

The Azure VM needs Docker Engine, Docker Compose, Caddy, and a dedicated
`redletter` account. That account must belong to the Docker group, which gives
it root-equivalent Docker access. The systemd release poller runs as that
account. Its timer checks GitHub every five minutes. An Azure network rule
allows ports 80 and 443 from the internet and restricts setup SSH to a trusted
address.

The host keeps its private configuration at
`/home/redletter/.red-letter/.env.production` with mode 600. Release files and
the current image state live in `/home/redletter/.red-letter/releases`. Docker
volumes survive image updates. Set up and test database and media backups
before relying on production data.

## Private configuration

The host file contains distinct random values for `POSTGRES_PASSWORD`,
`DB_OWNER_PASSWORD`, `DB_READER_PASSWORD`, `DB_PUBLISHER_PASSWORD`, and
`PUBLISHER_TOKEN`. Model configuration uses the embedding and editorial
endpoint, model, and key settings described in `backend/README.md`. Keep all
values out of source control and back up the file securely.

The newsroom starts in `shadow` mode and does not publish articles. Configure
and verify an AI provider before changing `RED_LETTER_NEWSROOM_MODE` to
`publish`. Provider calls may incur charges, so set provider spending controls
and `RED_LETTER_MODEL_DAILY_CALLS` based on the chosen plan. RSS polling uses
the 270-source production registry and a 60-minute successful interval.
Failures and server `Retry-After` responses can delay a poll. Full-body and
image retrieval still require their explicit source grants.

The reader returns 503 until it has a published edition. The target of 100
articles is a planning target and cannot be guaranteed. Review generated output
and image rights before publication.

## Domain and operations

Set the `redletter.page` A record to the Azure public IP. The current DNS
response is the Name.com parking address. The release poller installs the Caddy
configuration from each production release, and Caddy requests HTTPS after the
A record changes. Keep the current website in place until the new endpoint is
healthy over HTTPS and the first edition is ready.

Monitor memory, disk space, free-service use, the free allowance expiry, model
usage, and network egress. The Azure VM and disk allowances are time-limited,
and use above their allowances can incur charges. Release assets provide
versioned images for rollback, but database migrations may not be reversible.

Inspect services with `docker compose -f
/home/redletter/.red-letter/current/compose.production.yaml ps` and inspect the
release poller with `systemctl status red-letter-release-poll.timer`.
