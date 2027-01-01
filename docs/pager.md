# Red Letter Pager

Pager runs on your workstation and connects over OpenSSH to the existing
production VM. The server exposes a versioned administration gateway to the
SSH account. The public reader has no administrative endpoint.

## Install and connect

After the release and host bootstrap in [release recovery](release-recovery.md),
run these commands from the repository root on your workstation.

```sh
mkdir -p "$HOME/.local/bin"
install -m 755 ops/pager/red-letter-pager "$HOME/.local/bin/red-letter-pager"
export PATH="$HOME/.local/bin:$PATH"
export RED_LETTER_SSH_IDENTITY="$PWD/.deployment/azure-prod"
red-letter-pager doctor
red-letter-pager status --json
red-letter-pager
```

Pager defaults to `redletter@redletter.page`. Use `--host` for an SSH
configuration alias and `--identity` for another authorized identity.
OpenSSH requires an already verified host key in `known_hosts`. Verify the
fingerprint through your trusted VM access channel before adding a new host
key. The staging host can be set with `RED_LETTER_STAGING_SSH_HOST`.
No private key or API key belongs in a command argument.

The dashboard uses arrow keys to switch views and select rows. Enter opens
details, `/` searches the current view, `r` refreshes, `:` opens the
command prompt and `q` exits. The same commands work directly in a shell.

## Daily operations

```sh
red-letter-pager feed list
red-letter-pager feed test <feed-id>
red-letter-pager feed edit <feed-id>
red-letter-pager feed add
red-letter-pager feed disable <feed-id>
red-letter-pager config show
red-letter-pager config edit RED_LETTER_EDITOR_TARGET
red-letter-pager pipeline pause poll
red-letter-pager pipeline resume poll
red-letter-pager edition explain
red-letter-pager edition stage
red-letter-pager operation show <operation-id>
red-letter-pager job explain <job-key>
red-letter-pager analytics status --hours 24
red-letter-pager analytics dump --hours 168 --output week.json
red-letter-pager analytics trace <run-uuid>
red-letter-pager deploy status
red-letter-pager data tables
red-letter-pager data rows newsroom_jobs --offset 0 --limit 25
```

Feed editing opens a local JSON editor. Review each source's retrieval,
model-use, publication and image permissions before saving. Database browsing
is read-only and restricted to supported tables. Pipeline actions are queued
and return an operation ID. Check its status with `operation show`.
Publishing still requires the evidence, review and edition gates.

The Analytics view includes diagnostic issues, stage and model outcomes,
current database pressure, host status and backup freshness. Use an export to
capture a seven-day timeline for incident investigations. See [diagnostics](diagnostics.md)
for the available fields, report windows and exit statuses.

## Credentials

```sh
red-letter-pager secret rotate gemini
red-letter-pager secret verify gemini
red-letter-pager secret history gemini
red-letter-pager secret rollback gemini <version-from-history>
```

Rotation asks for the new key with terminal echo disabled. The key travels
over SSH standard input and is verified before activation. The server stores
versioned credential files in the protected volume and only references and
metadata in PostgreSQL. Failed verification leaves the active version
unchanged. Rollback verifies the selected version again. Revoking an old key
at the provider is a separate action. `secret unset` disables the active
reference. Unbound legacy keys require re-entry.

## VM and Azure commands

```sh
red-letter-pager vm shell
red-letter-pager azure -- account show
red-letter-pager azure -- vm list --output table
```

`vm shell` opens a normal SSH session with the account's existing privileges.
`azure` runs the locally installed Azure CLI with your existing login and
permissions. Use `az login` yourself when the CLI requires authentication.
If Azure CLI is installed on the VM and separately authenticated,
`red-letter-pager vm azure-shell` opens a VM shell for those commands.
Azure access and Docker access are powerful host privileges. Use the shell
only for deliberate operations.

`access repair` can replace a single-address SSH NSG rule after checking its
association with the VM and asking for confirmation. Supply the subscription
through the active Azure CLI context and the exact resource names. This
changes who can reach SSH, so verify the displayed old and new addresses.
