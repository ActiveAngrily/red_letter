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

## Browser workspace

Run `red-letter-pager web` from your workstation. Pager opens a private
per-launch link in your browser and authenticates requests using a capability
stored in that browser tab. The link is equivalent to local administrative
access; share neither the link nor the session token. The address bar displays
the workspace's ordinary local URL after the capability is imported.

```sh
red-letter-pager web --port 8765
red-letter-pager web --write
red-letter-pager web --port 0 --no-browser
red-letter-pager --env staging web --port 0
```

The dashboard binds to `127.0.0.1` and connects over the existing authenticated
SSH gateway. It requires no browser-facing admin endpoint or additional VM
service. The appearance menu changes between light, dark and system themes.
Use Cmd/Ctrl+K to navigate and Cmd/Ctrl+B to toggle the sidebar. Open Assistant from the top bar to keep the conversation beside any workspace page. Use the expand button on the dock for the full conversation workspace. Both views share the active chat, draft and up to eight recent session conversations. Replies support safe Markdown, including tables and code blocks, and can be copied or branched from their checkpoints. Stop the
local process with Ctrl+C; launch again to create a new private session.

| Workspace | Function |
| --- | --- |
| Overview | Edition capacity, hourly newsroom activity, polling health and issues |
| Editions | Edition inventory and diagnostics in adjacent tabs |
| Pipeline | Stage activity and model quotas, with additional records in the More menu |
| Sources | Searchable feed health, filters and a link to feed management |
| SQL Editor | Read-only SQLite samples, schema explorer, syntax highlighting, live SQL validation, keyword and column autocomplete, formatting, selected-statement execution, multiple query tabs, schema-only query plan, query history and CSV export |
| Administration | Settings, structured feed management, job recovery, terminal and infrastructure tabs |
| Edition diagnostics | Select an edition and inspect recorded capacity, desk coverage, assignment and evidence holds, and available article-quality metrics |
| Assistant | Open the persistent right-hand panel from any page to ask the locally authenticated Codex CLI about newsroom analytics; restore a completed turn as a new conversation |

The local browser assets include shadcn registry components and Radix
interactions for workspace tabs and menus. The checked-in bundle is delivered
by the Python server. Node is needed only when rebuilding UI components.
From the repository root, run:

```sh
npm ci --prefix ops/pager/ui
npm run --prefix ops/pager/ui build
```

The component source is under `ops/pager/ui/src` and the registry license is
included under `ops/pager/ui/LICENSE.shadcn`.

SQL samples use the gateway's named table views, following each table's
existing sort order. Results describe the selected samples; full PostgreSQL
counts, unrestricted historical queries, and database mutations are outside
this workspace. A live SQL endpoint would require a separate restricted
PostgreSQL login and deployment of the corresponding gateway service. The
protected production credential store remains enabled.

Launch with `red-letter-pager web --write` to authorize owner administration for the
private browser session. Commands are confirmed before execution and use the
workstation's Azure identity or the owner SSH connection. The Terminal has a Sign in
to Azure action. Workstation sign-in can open the browser. VPS sign-in streams a
device code and is subject to the organization's Azure authentication policies.
The runner bounds output and command duration and retains the current output in
memory. Cancel stops the local command process. For a remote command, check the
actual resource state after cancellation. Use the native shell for password
prompts, interactive programs and credential rotation.

The SQL editor supports Ctrl+Space for completions, Cmd/Ctrl+Shift+F for
formatting, Cmd/Ctrl+Enter for execution and Cmd/Ctrl+Shift+Enter for a
selected statement. Validation prepares SQL against empty schema-only tables
without executing queries or fetching table data on each keystroke.

```sh
red-letter-pager vm shell
red-letter-pager vm azure-shell
red-letter-pager azure vm list
```

The persistent Assistant requires `codex` on your local PATH and a ChatGPT sign-in. Check the sign-in state or authenticate interactively using the existing Codex sign-in workflow. Launch Pager from your normal workstation Terminal so the CLI can access its usual local OAuth configuration and runtime directories.

```sh
codex login status
codex login
```

The Assistant sends bounded aggregate diagnostic and newsroom context to the local Codex CLI, uses
read-only execution with external tools disabled, and retains its conversation
in memory for up to 15 minutes. Queries consume your associated Codex account's
usage allowance. Pager's deterministic diagnostics run without model requests.
Detailed web diagnostics cover six hours to keep database load bounded; the
terminal export supports longer windows up to 720 hours.

Pager's interface draws on workspace, editor and conversation patterns from
[Databricks](https://docs.databricks.com/gcp/en/workspace/navigate-workspace),
[Prompt Kit](https://github.com/ibelick/prompt-kit/blob/main/llms-full.txt) and
[AI Elements](https://ui.shadcn.com/docs/ai-elements).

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
