# Production deployment

The `prod` branch runs backend and frontend checks. Deployment is disabled until
the `PRODUCTION_DEPLOY_ENABLED` repository variable is set to `true` and the
production environment and host are configured. Once enabled, a successful push
to `prod` builds one application image and sends it to the host. Pull requests
only run checks. Deployments are serialized, use a pinned SSH host key, and skip
activation if a newer `prod` commit is already available.

The application container includes PostgreSQL, the reader, publisher,
newsroom worker, scheduler, and frontend. Persistent Docker volumes hold the
database and media. It listens on the host's loopback port 3000; an independently
configured HTTPS reverse proxy must expose it on the domain. The proxy, firewall,
domain DNS, backups and monitoring are not provisioned by the workflow.

## Host and secrets

Provision the host within the approved budget, install Docker and its Compose
plugin, and arrange a reverse proxy with valid TLS. Give the deployment account
access to Docker, create `~/.red-letter/.env.production` owned by that account
with restrictive permissions, and keep a secure backup. Docker group access is
effectively root access, so use a dedicated account and key. The existing site
should remain in service until the new host has a populated edition and has been
checked through HTTPS.

Set these secrets in the GitHub `production` environment:

- `PRODUCTION_HOST`: the host's address or DNS name.
- `PRODUCTION_USER`: the dedicated deployment account.
- `PRODUCTION_SSH_KEY`: its private Ed25519 key.
- `PRODUCTION_KNOWN_HOSTS`: the host key, verified through a trusted channel.

The host must accept SSH connections from GitHub-hosted runners. Do not disable
host-key checking to make this work. Protect the `prod` branch and production
environment as appropriate for the repository; a push to `prod` deploys code
with the deployment account's privileges once the variable is enabled.

## Private configuration

The environment file requires `POSTGRES_PASSWORD`, `DB_OWNER_PASSWORD`,
`DB_READER_PASSWORD`, `DB_PUBLISHER_PASSWORD`, and `PUBLISHER_TOKEN`. Use
distinct, randomly generated URL-safe values. It also needs the embedding and
editorial endpoint, model and key settings described in `backend/README.md`.
Never commit these values. Choose the provider and verify its costs before
adding credentials; the model worker can make many calls. Set an appropriate
`RED_LETTER_MODEL_DAILY_CALLS` limit and provider-side spending controls.

The newsroom defaults to `shadow`. Set `RED_LETTER_NEWSROOM_MODE=publish` in
the private file only after the source grants, model settings, and output have
been reviewed. Production feed configuration uses a 60-minute successful poll
interval; failures and server Retry-After instructions can delay the next poll.
Discovery feeds alone do not grant permission to retrieve or publish full text
or images. Review the registry and its body and image grants before publication.

The reader returns 503 until an edition has been published. After the first
deployment, verify the services, model access, source retrieval, image rights,
publication, and the rendered edition before changing DNS. The 100-article
target is not a guarantee of output or quality.

## Operations

Docker volumes survive image updates, but they are not backups. Establish and
test off-host PostgreSQL and media backups before relying on production data.
Monitor available disk, memory, service health, the free-usage allowances and
their expiry, model usage and network egress. The free Azure VM and disk
allowances are time-limited and excess use can incur charges.

To inspect a release, connect to the host and use `docker compose -f
~/.red-letter/releases/<commit>/compose.production.yaml ps`. Rollbacks require
the previous image and release configuration and must take database migration
compatibility into account; the deployment workflow does not automatically
reverse database migrations.
