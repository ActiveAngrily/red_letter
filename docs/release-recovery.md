# Release and recovery

## Release contract

A push to `prod` runs backend, reader, administration and disposable newsroom
checks. The release job builds one production image, boots and restarts that
exact image without network access, generates an SPDX inventory and signs the
manifest with GitHub Actions provenance. The manifest binds the image ID,
archive, Compose file, feed registry, Caddy file, administration script,
Pager gateway, runner, SBOM and migration hashes to the source commit and
workflow run. The release is uploaded as a draft and published only after
all assets exist. Existing releases are never overwritten by the workflow.

The host verifies the manifest with the bundled attestation, expected
repository, workflow, `refs/heads/prod`, source commit and hosted runner
identity. It verifies each asset hash before loading the image. A release
name or GitHub's transfer digest alone cannot establish provenance. Enable
protected `prod` and immutable releases in the repository settings where
available. These settings are external to this repository and must be
verified by the owner.

Staging and pull requests build and boot a disposable candidate. A declared
additive migration can receive automatic rollback authorization when its first
line is `-- red-letter: additive-rollback`, all historical migration bytes
are unchanged, and CI boots the exact previous source commit, upgrades the
same isolated database with the candidate, then boots the old application
against the upgraded database. The signed manifest records the tested base
commit and migration hashes. This test checks startup and a preserved
sentinel record. It cannot prove every application-level data behavior.
Review migration semantics and add representative upgrade tests when needed.
Unmarked or changed historical migrations require an explicit operator
deployment after a verified backup and recovery review. A skipped base commit
also requires review when its migration inventory differs from the installed
one.

## Host behavior

The stable runner takes an exclusive lock. It checks the actual container
image, migration names, health, reader, publisher, scheduler and worker
processes. It checks available disk space, verifies Caddy and Compose
configuration, and boots the candidate against fresh disposable storage on a
network-isolated container with generated credentials. The live switch uses
the existing `red-letter-prod` Compose project and its named volumes.
Caddy is reloaded only after application health succeeds, and the local TLS
ingress is checked before the current marker changes.

A durable operation journal records the previous release and schema before
switching. Failure quarantines the candidate and attempts application
rollback only under the matching-schema or tested-additive contract. Additive
migrations remain in the database after application rollback. The active
schema record tracks that state. Interrupted switches are reconciled on the
next invocation. A failed or repeatedly interrupted rollback is held for
owner intervention. The runner never restores, removes or replaces a
production database or media volume.

The runner retains the current release, the two most recent catalog entries
and any explicit pin. Cleanup only removes cataloged release directories and
their application image tags. Docker refuses to remove an in-use tag.
Uncataloged files and volumes are left for inspection. The production
container uses three 10 MB log files. Host journald and Caddy log limits remain
host configuration responsibilities.

## Bootstrap and compatibility

The installed service currently invokes a script through the mutable
`current` symlink. The existing release has no signed manifest. Installing
this code in the repository alone does not establish provenance for that
release or change the service. Perform the following as an authorized owner
during a maintenance window, after verifying a recoverable backup.

1. Stop the release timer and wait for the poll service to finish. Inspect
   the actual container image ID, current marker, symlink, Compose config,
   schema migration names and backup status. Preserve the currently running
   image and its release directory. Do not modify secrets.
2. Obtain a trusted, clean checkout at the exact current release commit.
   Independently establish that the running image was built from that commit
   and review the migration contents and installed configuration. Legacy
   metadata cannot prove this relationship. If it cannot be established,
   leave automated promotion stopped and investigate.
3. Install the reviewed `ops/deploy-release.sh` as the stable executable
   `/usr/local/libexec/red-letter/deploy-release`, owned by root and not
   writable by the release user. Despite its compatibility filename, the
   executable uses Python 3.10 or newer. Install the reviewed
   `ops/red-letter-release-poll.service` and timer into systemd, then reload
   systemd. The service requires Docker Compose v2, Python 3, a recent
   GitHub CLI with `attestation verify` and its supported trust roots, curl,
   and Caddy. Check the service account's Docker and Caddy access and its
   writable `.red-letter` directory. The GitHub CLI cache is placed there.
   Verify that public release downloads and Sigstore trust-root retrieval
   work under the service restrictions. Do not install a broad personal
   access token to work around a failure.
4. As the same `redletter` service account, run the installed runner with
   `--adopt-current /path/to/reviewed/checkout`. It checks the marker,
   checkout commit and clean migration files, image ID, live health,
   database migration names, and configuration. The resulting catalog entry
   is explicitly labeled `local-adoption`. It is an owner assertion, and
   is never presented as an attestation.
5. Run `--status` and a manual service check. The first new release must
   contain the complete signed asset set, including `pager-gateway.py`.
   The old poller downloads only its original asset list and cannot perform
   this bootstrap. Re-enable the timer only after the stable service and
   adopted baseline have been checked.

The existing `.env.production` stays at
`/home/redletter/.red-letter/.env.production` with mode 600. Each release
has a symlink to that file. The stable runner never copies the credential
values. The existing Compose project and its database/media volume names
remain unchanged.

## Inspect, pin and recover

On the VM, use the root-owned executable as the release service account.
These commands change local release-control state where indicated.

```sh
/usr/local/libexec/red-letter/deploy-release --status
systemctl status red-letter-release-poll.timer
sudo journalctl -u red-letter-release-poll.service -n 100 --no-pager
```

A pin selects a specific published, verified commit on subsequent polls.
It does not clear quarantine or bypass schema checks.

```sh
/usr/local/libexec/red-letter/deploy-release --pin <commit-sha>
/usr/local/libexec/red-letter/deploy-release --unpin
/usr/local/libexec/red-letter/deploy-release --clear-quarantine <commit-sha>
```

Inspect the incident and fix its cause before clearing quarantine. A failed
automatic rollback leaves `release-state/operation.json` in the `held`
phase. Stop the timer before repair. Inspect the journal, actual image,
database schema, public ingress and last known-good catalog entry. Never
restore an older database automatically. Use a separately verified backup and
an isolated restore rehearsal for data recovery. If the candidate has an
unreviewed schema change, a compatible rollforward or an owner-reviewed
restore may be necessary.

For a reviewed schema change, first verify the backup and recovery procedure.
The following explicit command permits the change and disables automatic
rollback when no tested compatibility contract exists.

```sh
/usr/local/libexec/red-letter/deploy-release --deploy <commit-sha> \
  --allow-schema-change --backup-manifest /var/backups/red-letter/<backup>/manifest.json
```

The runner checks the encrypted parts' hashes, the current release identifier
and a 24-hour freshness window. The owner must also verify decryption and
restore the backup in an isolated environment before authorizing a schema
change. A matching manifest alone cannot prove that recovery works.

## Backups and monitoring

The host tools require `age` and an owner-controlled age public recipient.
Keep the corresponding private identity off the VM. The encrypted backup
includes a consistent PostgreSQL dump, immutable media, credential files and
the production environment file. A legacy installation has no credential
files, and its manifest marks the credential archive as absent. Its database
and environment still contain the legacy credential state.

Install the reviewed host scripts and units as root during bootstrap. Create
`/var/backups/red-letter` as a root-owned directory with group `redletter`,
mode `2750`. Install `ops/host/backup.py` as
`/usr/local/libexec/red-letter/backup`, and
`ops/host/credential-bundle.py` as
`/usr/local/libexec/red-letter/credential-bundle`. Create
`/etc/red-letter/backup.conf` with mode `0600` and the public setting
`AGE_RECIPIENT=age1...`. Install the backup and watchdog service and timer
files from `ops/` into `/etc/systemd/system`, then run
`sudo systemctl daemon-reload`. Test a backup and the watchdog before
enabling their timers. Do not enable a backup timer until storage capacity
and an off-VM copy destination are arranged. Local backups are not
automatically deleted.

```sh
sudo systemctl start --wait red-letter-backup.service
sudo systemctl start --wait red-letter-watchdog.service
sudo systemctl enable --now red-letter-backup.timer red-letter-watchdog.timer
systemctl list-timers 'red-letter-*'
```

The watchdog reports readiness failures to systemd and the journal. Configure
an external alert destination separately to detect VM outages. Copy encrypted
backup directories to an approved off-VM location. On a trusted recovery
machine, verify the manifest hashes and decrypt the database into a disposable
PostgreSQL instance with pgvector. Restore media and credentials into new
private directories. Check schema, article counts, evidence references and
reader behavior before considering a production restore. Never mount production
volumes in a restore rehearsal. The credential-bundle restore command accepts
an owner-held identity and a new output directory. It does not install files
into the running service.

```sh
age -d -i /path/to/owner-identity /path/to/backup/database.dump.age | pg_restore --list
sudo /usr/local/libexec/red-letter/credential-bundle restore \
  --bundle /path/to/backup/credentials.tar.age \
  --identity /path/to/owner-identity --output /path/to/new-private-directory
```

After an owner repairs the running application and data, `--resolve-held
<commit-sha>` verifies the chosen candidate or previous release, its
configuration, actual image, database schema, health and ingress before
clearing the journal. It does not repair the service itself. Re-enable the
timer only after resolving the incident and choosing the intended pin.

## Operational checks

The production host runner and daily encrypted backup timer are enabled on the
existing VM. Encrypted backup copies have been verified and restored in an
isolated environment. Keep a separate, securely stored copy of the backup
recipient identity and rehearse owner recovery periodically.

Automatic off-VM copies, external alert delivery and retention policies require
separate configuration. A host-only health check cannot detect a fully
unavailable VM. Verify branch protection and immutable-release settings in the
repository settings when changing the release process.
