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

Connect using the SSH identity.

```sh
ssh -t -i .deployment/azure-prod -o IdentitiesOnly=yes redletter@redletter.page redletter-admin
```

Run this from the repository root on the machine that holds the existing SSH key. The Azure network security group `red-letter-prodNSG` permits SSH from the owner's configured public IP. If your internet connection changes and SSH times out, open the Azure portal, select the NSG, open **Inbound security rules**, and update `TemporarySetupSSH` to your current single IP address using **My IP address**. Keep the destination service set to SSH.

Press Tab to move between views, arrows to select a row, Enter for details, `/` to search, `r` to refresh and `q` to quit. The console shows context-specific controls in its footer and supports a terminal of at least 52×14 characters.

| View | Controls and information |
| --- | --- |
| Overview | Newsroom mode, counts, source health, jobs, editorial reviews and issue state |
| Feeds | `e` edit, `n` add, `b` record publisher approval and full retrieval hosts, `f` enable/disable, `t` test, `p` schedule, `a` poll all, `x` reset |
| Settings | `e` edit, `n` create a `custom.name` JSON parameter, `x` reset |
| Models | `g` configure Gemini, `V` verify Gemini, `o` configure OpenRouter, `v` verify OpenRouter, `e` edit model/prompt/credential, `x` reset |
| Newsroom | Browse clusters, assignments, sources, jobs, drafts, reviews, and model calls; `j` retry eligible held job |
| Editions | `a` stage current issue, `p` publish due complete issue in publish mode |
| Images | Candidate, asset and article revision provenance |
| Database | `g` table selection, Page Up/Down pages; SSH owner can run a bounded read-only SQL query using `s` |
| History | Audited value changes and eligible restores using `x`; secret values are masked |
| System | Container, release and host resource state |
| Access | `n` issue expiring role token, `x` revoke |

The same protocol can be scripted through SSH standard input on the owner account.

```sh
printf '%s\n' '{"action":"table","table":"feed_reports","limit":20}' |
  ssh -i .deployment/azure-prod -o IdentitiesOnly=yes redletter@redletter.page redletter-admin --json
```

Runtime settings and source overrides are stored as rows in PostgreSQL. Services refresh their configuration every five seconds. Feed overrides merge with the shipped registry by source ID. Custom settings and role instructions are passed to the editorial model, while implemented settings control the worker itself.

### Configure the automatic newsroom

Open the **Settings** view and use `/` to find each setting. Select it, press `e`, enter the indicated value and confirm.

| Setting | Production value |
| --- | --- |
| `RED_LETTER_NEWSROOM_MODE` | `publish` |
| `RED_LETTER_POLL_PAUSED` | `false` |
| `RED_LETTER_EMBEDDING_PAUSED` | `false` |
| `RED_LETTER_MODEL_PAUSED` | `false` |
| `RED_LETTER_FEED_FIXED_INTERVAL` | `true` |
| `RED_LETTER_REQUIRE_FULL_ARTICLE_EVIDENCE` | `true` |
| `RED_LETTER_MODEL_PROFILE` (Models view) | `openrouter-gemini-free` |

The **Overview** shows source health and permission counts. Open **Feeds**, search for a publisher and press Enter to inspect its approval basis, authorized article and image hosts and last polling state. Use `b` to approve a newly cleared direct publisher and enter its exact hosts, or `e` to modify an individual permission or polling interval. The `full+rss` label indicates a full-page source with a corroborative RSS fallback. `p` marks the selected feed due for the next scan. `a` polls all enabled feeds immediately.

The **Models** view shows the built-in system prompt in the details for each role's `_INSTRUCTIONS` setting. Press Enter to read the prompt and `e` to change the additional live instructions. The [writer system prompt](../backend/prompts/writer.txt) defines the newsroom lead, reporting depth, attribution and the structured paragraph evidence contract.

In **Newsroom**, press `g` to select assignments, snapshots, drafts, reviews or model calls. Use `/` to filter the table and Enter to inspect an individual record. In **Editions**, review the current and next issues. A complete, reviewed issue is activated automatically at the scheduled UTC boundary in publish mode.

Viewer, editor and administrator tokens have different capabilities, and expire between 1 and 720 hours after issue. The restricted console account uses SSH public-key authentication plus a token prompt and a forced administration command; it has no Docker or general shell access. The SSH owner can issue and revoke tokens and inspect database records. Keep the owner key and delegated tokens private.

## Pipeline and maintenance

The production registry starts with 270 endpoints on a fixed hourly successful poll interval. It records owner-confirmed full-page retrieval, editorial synthesis and image permissions for 224 direct publisher endpoints. The 46 aggregator feeds supply discovery signals. Previously cleared publisher feed summaries remain available as explicitly labelled corroboration if full-page retrieval is unavailable. Production requires full-page or publisher API evidence for every article. Source access controls, item-specific image grants, attribution and contextual image metadata still apply. Backoff and Retry-After may delay individual polls. Embedded discovery and clustering can run before an editorial key is present.

Check the Overview and Newsroom views to determine whether an issue is missing a section, waiting for evidence, awaiting review, staged or published. Free model budgets can delay work until the next window. Shadow mode keeps review private. Publish mode enables verified scheduled and correction publication.

Monitor container health, disk usage, memory, Azure free allowance and OpenRouter model-call usage. Back up both database and media volumes regularly. The production image can be rolled back to a previous release, although schema changes may require a compatible application version and tested backup. The release runner retains the current release, recent rollback candidates and any pinned release. See [Release and recovery](release-recovery.md) before changing release state.
