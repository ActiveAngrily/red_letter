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

## SSH administration console

Connect using the production SSH key and run `redletter-admin`. The dashboard
runs on the VM and calls the Rust backend using a private, local database
connection. Tab switches screens, Enter opens a record, `/` searches, `r`
refreshes, and `q` exits. Screen-specific controls are shown at the bottom.
The console requires a terminal of at least 52 columns and 14 rows; 100×30 is
recommended. There is no HTTP administration route.

The installed `/usr/local/bin/redletter-admin` launcher follows the current
release symlink, so new production releases update the terminal interface.
The initial installation requires placing the launcher on the host and
installing the versioned `redletter-admin.py` release asset (the old release
poller does not know about this asset). Future releases include both the
console asset and the updated release poller.

- **Feeds** shows source health, policy grants and schedules. Enter inspects all
  source fields, `e` edits a field as JSON, `n` adds a discovery feed, `f` toggles
  eligibility/polling, `t` tests retrieval without storing results, `p` schedules
  a poll, `a` runs a complete poll, and `x` restores the shipped default or
  removes a custom source. Feed IDs must be unique. New feeds default to discovery
  only. Explicitly record retrieval and image permissions before enabling them.
- **Settings and Models** show effective values and where they originated. `e`
  edits them, `x` removes an override, and `n` adds a `custom.name` parameter
  (JSON) in Settings. Custom parameters and role instructions are supplied to
  editorial models. They do not implement new application behaviour. The
  model pause switch stops automatic embedding and editorial model calls.
  Configure endpoint/model/key and the model-call limit before enabling calls.
  Existing API credentials are masked; new keys are stored in a separate private
  database table accessible to the newsroom publisher role and database owner.
- **Newsroom, Editions, Images, Database** provide browsable, searchable records
  and detail views. `g` selects another table; Page Up/Down pages through records.
  `j` retries a current writer job held by a processing error. Review decisions
  remain part of immutable editorial lineage. Editions can stage the current
  slot (`a`) or activate a staged, verified current slot (`p`) in publish mode.
  The existing 00:00 and 12:00 UTC publication slots remain in effect. The
  SSH owner can execute bounded read-only SELECT/WITH queries (`s` in Database).
- **History** records configuration mutations with actor and previous/new values.
  `x` restores a configuration or source change. Credential values are never
  recorded in audit history. Access tokens are shown only at creation, stored
  as hashes and expire after 1–720 hours. Revoked tokens immediately fail
  subsequent requests. Viewer tokens inspect data, editor tokens also manage
  feeds and retry failed jobs, and administrator tokens can change settings and
  initiate publication. Only the SSH owner can issue and revoke access tokens
  or use the unrestricted read-only SQL console.

Overrides are persisted in PostgreSQL, and each service refreshes configuration
approximately every five seconds. Already-running operations and scheduled
sleep intervals may complete using earlier settings. Feed overrides survive
releases and are merged with newly shipped sources by ID. Source-body and image
policy changes use the existing provenance/version checks. A configuration
refresh failure pauses model requests and makes retrieval fail closed. Keep
regular backups of the database and media; the database also holds settings
and model credentials.

The SSH owner can export a bounded response as JSON by piping a request into
`redletter-admin --json`, for example:

```sh
printf '%s\n' '{"action":"table","table":"feed_reports","limit":20}' | redletter-admin --json
```

A restricted SSH account may be set up with a forced command of
`sudo -n /usr/local/bin/redletter-admin --restricted`, a separately authorized
SSH public key, and a sudoers entry allowing only that exact command. Use
`restrict,pty,command="..."` in its `authorized_keys`, no Docker group, and no
password login. Its terminal prompts for a role token before opening. The token
is sent in the subprocess's stdin, never in an argument or export. Access tokens
are application credentials and still require an authenticated SSH connection.
Do not grant delegated users the production Docker group or the SSH owner key.
