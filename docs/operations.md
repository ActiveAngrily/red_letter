# Production operations

## Deployment

Production is hosted at [redletter.page](https://redletter.page). Caddy runs on the Azure VM and serves HTTPS by proxying to the application container on loopback port 3000. PostgreSQL, reader, publisher, scheduler, newsroom worker, local embeddings and frontend share the image, with PostgreSQL and media in named volumes. The reader and publisher API ports remain internal.

The `prod` branch triggers [production CI](../.github/workflows/production.yml). GitHub Actions tests backend and reader code, runs the administration integration check, builds the application image and publishes a SHA-addressed release. The VM checks public release metadata every five minutes, validates the release asset digests, loads the image and activates the Compose configuration. A pull request runs checks; it does not deploy.

The verified release and recovery procedure, including the required one-time host bootstrap, is in [Release and recovery](release-recovery.md). The host release files live in `/home/redletter/.red-letter/releases`. The `current` symlink selects the installed release. Inspect the host over SSH.

```sh
ssh -i .deployment/azure-prod -o IdentitiesOnly=yes redletter@redletter.page
systemctl status red-letter-release-poll.timer
sudo journalctl -u red-letter-release-poll.service -n 50 --no-pager
docker compose -f /home/redletter/.red-letter/current/compose.production.yaml ps
docker logs --tail 100 red-letter-prod-production-1
```

To trigger a check for an already published release, run the following on the VM.

```sh
sudo systemctl start --wait red-letter-release-poll.service
```

## Secrets

The host's protected `/home/redletter/.red-letter/.env.production` file contains database and publisher credentials. It was initialized for the existing volumes. Keep its permissions at 600 and retain the matching values during deployments. The released image, Compose file and GitHub repository contain no live database password or provider key.

| Credential | Location |
| --- | --- |
| PostgreSQL administrator | `POSTGRES_PASSWORD` in the host environment file |
| Schema owner, reader, publisher | `DB_OWNER_PASSWORD`, `DB_READER_PASSWORD`, `DB_PUBLISHER_PASSWORD` in the host environment file |
| Private publisher API | `PUBLISHER_TOKEN` in the host environment file |
| OpenRouter | `RED_LETTER_OPENROUTER_KEY` in the private administration secret store |
| SSH identity | Local private key in `.deployment/azure-prod` |
| Delegated console access | Expiring role token, stored as a hash in the database |

Open the host file only through an authenticated SSH session if infrastructure configuration needs maintenance.

```sh
ssh -t -i .deployment/azure-prod -o IdentitiesOnly=yes redletter@redletter.page
stat -c '%a %n' /home/redletter/.red-letter/.env.production
```

For a new, empty installation, generate random values with the image's `red-letter init-env` command and restrict the file before startup. Existing PostgreSQL passwords also reside in database role definitions, so updating the environment file alone is insufficient for a credential rotation of an initialized installation. Keep credentials and volume backups together securely.

Use the [model setup commands](model-setup.md) to configure or rotate the OpenRouter key. The release workflow uses GitHub's built-in job token, and the VM downloads published releases without a GitHub access token.

## Administration terminal

Run Pager from the workstation that holds the SSH identity.

```sh
export RED_LETTER_SSH_IDENTITY="$PWD/.deployment/azure-prod"
./ops/pager/red-letter-pager doctor
./ops/pager/red-letter-pager
```

The dashboard provides feed, configuration, newsroom, edition, analytics,
database, system and access views. Use the arrow keys to select a view or row,
Enter for details, `/` to search, `r` to refresh, `:` for the command prompt and
`q` to exit. See [Pager](pager.md) for commands and delegated access.

```sh
./ops/pager/red-letter-pager feed list
./ops/pager/red-letter-pager config show
./ops/pager/red-letter-pager edition explain
./ops/pager/red-letter-pager analytics status --hours 24
./ops/pager/red-letter-pager vm shell
```

The VM shell uses the SSH account's existing privileges. For Azure commands on
that VM, open `vm azure-shell` and authenticate with `az login --use-device-code`
when prompted by the CLI. Azure permissions follow the signed-in account.

## Credentials and pipeline controls

Use the hidden prompts for provider credentials. Failed verification leaves the
active version unchanged. Never put a key in a command argument or chat.

```sh
./ops/pager/red-letter-pager secret rotate openrouter
./ops/pager/red-letter-pager secret rotate gemini
./ops/pager/red-letter-pager secret verify gemini
./ops/pager/red-letter-pager secret history gemini
```

The active profile is `openrouter-gemini-free`. The editor uses the free
OpenRouter route and the writer and reviewer use Gemini. The [model setup](model-setup.md)
explains the local limits and provider billing checks. Feed permissions are
independent and should be updated only after confirming the relevant grants.

Production registers 270 endpoints, including 46 discovery aggregators.
Successful polling is spaced at 60-minute intervals, with failure backoff and
Retry-After respected. Check `edition explain` and `analytics status` for
missing desks, waiting evidence, reviews and quota deferrals. The target of 100
stories depends on eligible sources and successful review.

Monitor container health, disk usage, Azure allowance and model usage. Daily
encrypted backups currently remain on the VM unless copied separately.
[Release and recovery](release-recovery.md) describes backup, restore and
rollback procedures.
