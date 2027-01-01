# Red Letter Pager

Pager runs on your workstation and connects over OpenSSH to the existing
production VM. The server exposes a versioned administration gateway to the
SSH account. The public reader has no administrative endpoint.

## Install and connect

After the release and host bootstrap in [release recovery](release-recovery.md),
run these commands from the repository root on your workstation.

```sh
mkdir -p "$HOME/.local/bin"
ln -sfn "$PWD/ops/pager/red-letter-pager" "$HOME/.local/bin/red-letter-pager"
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

## Private production SSH

Enroll the workstation and VM in the owner's Tailscale network. Use the
VM's private address and existing OpenSSH public-key authentication.
The workstation authenticates to the private network through the owner's
account. OpenSSH separately verifies the server host key and the authorized
client key. Keep the VM's public reader available through HTTPS.

After verifying a new private SSH connection, use these entries in the
workstation's SSH configuration, filling in the VM's private address and
the existing identity file path.

```sshconfig
Host redletter.page red-letter-prod
    HostName <private-vm-address>
    User redletter
    HostKeyAlias redletter.page
    IdentityFile <absolute-identity-file-path>
    IdentitiesOnly yes
    StrictHostKeyChecking yes

Host red-letter-recovery
    HostName redletter.page
    User redletter
    HostKeyAlias redletter.page
    IdentityFile <absolute-identity-file-path>
    IdentitiesOnly yes
    StrictHostKeyChecking yes
```

The usual `red-letter-pager doctor` and dashboard use the private route.
Keep host-key checking enabled when switching addresses. Tailscale's
device address remains stable across changes in the workstation's public
IP. If the private network requires reauthentication, complete it with the
owner's account.

Check the server's device-key expiry periodically with
`ssh red-letter-prod 'tailscale status --json' | python3 -c 'import json,sys; print(json.load(sys.stdin)["Self"]["KeyExpiry"])'`.
Renew the server before expiry through the owner's Tailscale account.

The temporary public SSH rule can remain defined in the disabled (Deny)
state for emergency recovery. Pager verifies a private SSH connection, its
VPN interface address and the Azure VM identity before closing the rule.

The dashboard uses arrow keys to switch views and select rows. Enter opens
details, `/` searches the current view, `r` refreshes, `:` opens the
command prompt and `q` exits. The same commands work directly in a shell.

## Browser dashboard

Run `red-letter-pager web` from your workstation to open the browser dashboard.
It reads live data over the same authenticated SSH gateway as the terminal.
The dashboard listens on `127.0.0.1` only and requires no additional service or
port on the VM. It displays source and edition records, pipeline activity, model
usage, and host diagnostics. Use the refresh button to fetch a new snapshot.

```sh
red-letter-pager web --port 8765
red-letter-pager web --port 0 --no-browser
```

The second command selects an available port and prints the local URL. Stop the
local process with Ctrl+C. The terminal interface remains available for settings,
credential rotation, feed changes, and other privileged operations. The webview
shows live summary data even if the detailed diagnostics query is unavailable.
Detailed web diagnostics cover six hours to keep database load bounded; the
terminal export supports longer windows up to 720 hours.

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
permissions. Use `az login` and complete the browser-based MFA flow when
the CLI requires authentication.
If Azure CLI is installed on the VM and separately authenticated,
`red-letter-pager vm azure-shell` opens a VM shell for those commands.
Azure access and Docker access are powerful host privileges. Use the shell
only for deliberate operations.

`access repair` temporarily opens an existing single-address SSH NSG rule
for the specified public IPv4 address. It also supports a disabled (Deny)
rule. `access close` restores that rule to Deny after verifying the private
connection. If the second private check fails, Pager attempts to restore
the prior single-address rule. Supply the subscription through the active Azure CLI context
and confirm the displayed VM, NSG and address.

```sh
az login
red-letter-pager access repair --resource-group <resource-group> \
  --vm <vm-name> --nsg <nsg-name> --rule TemporarySetupSSH --ip <current-public-ip>
red-letter-pager --host red-letter-recovery doctor

red-letter-pager doctor
red-letter-pager access close --resource-group <resource-group> \
  --vm <vm-name> --nsg <nsg-name> --rule TemporarySetupSSH
```
