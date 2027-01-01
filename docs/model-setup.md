# Editorial model configuration

## Gemini writer and reviewer

The `openrouter-gemini-free` profile keeps the existing free Nemotron editor and uses Google's `gemini-3.5-flash-lite` for both writing and independent review. Edition layout stays deterministic. The Gemini endpoint and model are fixed by the profile, and requests do not enable Google Search or other paid tools.

Use a Google AI Studio project that is on the **free tier without billing enabled**. The selected project showed a limit of 500 Gemini requests per day and 15 per minute when configured; verify the current limits in [Google AI Studio](https://aistudio.google.com/rate-limit). The application limits Gemini to 480 attempts per Pacific day, 240 per UTC edition window and 12 per minute. `RED_LETTER_GEMINI_DAILY_CALLS` can lower the daily allowance; Google's own quota also applies to other clients of the same project. Calls that encounter rate limits are deferred. Google's free-tier terms allow submitted content to be used to improve its products.

Gemini does not expose the project's billing status through its inference endpoint. Do not enable billing on the project while using this profile without reviewing costs and obtaining approval: a later paid-tier upgrade could make model requests chargeable. The local call budget is not a monetary spending limit.

To configure the Gemini credential after the OpenRouter editor key, open the [Google AI Studio API keys page](https://aistudio.google.com/api-keys), copy a key belonging to the free project, and connect to the SSH console:

```sh
ssh -t -i .deployment/azure-prod -o IdentitiesOnly=yes redletter@redletter.page redletter-admin
```

Open **Models**, press `g`, paste the key into the masked prompt and confirm. The console validates the key against Google's model metadata before activating the profile. Press `V` to verify it later. The credential is stored in `admin_secrets` and is omitted from the settings and audit output. Changing profiles does not start or stop feed polling or change publication mode.

For an equivalent non-interactive console invocation, read the key privately from the terminal rather than putting it in the command line:

```sh
python3 -c 'import getpass,json; print(json.dumps({"action":"gemini_configure","key":getpass.getpass("Gemini API key: ")}))' |
  ssh -i .deployment/azure-prod -o IdentitiesOnly=yes redletter@redletter.page redletter-admin --json
```

The OpenRouter editor retains its own 48-attempt UTC daily allowance and editor limits. The mixed profile allows up to five additional editor attempts beyond the normal half-day OpenRouter window, within the daily and editor limits. This keeps older writer and reviewer calls from blocking commissioning after a profile switch. The combined profile can commission up to 100 articles per 12-hour edition at the default Gemini budget, but verified source availability, review decisions, retries and shared provider usage determine actual output.

## OpenRouter-only profile

The `openrouter-nemotron-free` profile uses [NVIDIA Nemotron 3 Ultra (free)](https://openrouter.ai/nvidia/nemotron-3-ultra-550b-a55b:free) through OpenRouter's chat-completions endpoint for every editorial role.

| Setting | Value |
| --- | --- |
| Endpoint | `https://openrouter.ai/api/v1/chat/completions` |
| Model | `nvidia/nemotron-3-ultra-550b-a55b:free` |
| Editorial roles | Editor, writer, validator, optional edition model |
| Routing | Provider fallback disabled and maximum input/output price set to zero |
| Response | Single JSON object, with role-specific output limits and reasoning excluded from the answer. Complete editor decisions can be retained when a response reaches its output limit. |
| Application budget | At most 48 editorial requests/day, 18/minute and 24 per UTC half-day window |
| Commissioning | Up to 10 new ordinary commissions per 12-hour window with the default budget |
| Embeddings | Pinned local MiniLM-L6-v2 CPU model; no OpenRouter embedding calls |
| Edition layout | Deterministic priority layout by default |

The free variant does not advertise native JSON mode. The adapter requests JSON in the prompt and validates parsed output using the newsroom's existing response and evidence checks. Rate-limited calls are deferred. The editor can retry failed requests within a five-attempt ceiling and a three-successful-request ceiling per half-day. Every attempt still counts towards the overall free request budget. The model-call ledger enforces the configured budgets across worker processes.

OpenRouter's [free-model limits](https://openrouter.ai/docs/api/reference/limits) are 20 requests/minute and 50 requests/day on an account without qualifying credits. Free capacity and availability may vary. An editor call plus independent writer and reviewer requests consume the same quota. A 100-new-story edition exceeds that allowance; actual throughput also depends on holds, rewrites and verified source availability.

The [local embedding model](https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2) is quantized, pinned by revision and SHA-256 hashes, and installed when the application image is built. The production worker embeds in bounded batches even while editorial model calls are paused or an API key is missing.

The [provider notice](https://openrouter.ai/nvidia/nemotron-3-ultra-550b-a55b:free) says NVIDIA logs free-route requests and excludes confidential information and personal data. Review eligible source permissions and model inputs for this restriction before enabling the worker. The local worker handles discovery separately.

## Configure the production API key

1. Sign in to [OpenRouter](https://openrouter.ai/keys). Create an API key named `Red Letter production` in the intended workspace and copy the key privately. Set a $0 credit ceiling for a free-only trial. The dashboard warns that exhausted keys can be rejected. Keep the price and route restrictions in the application enabled.
2. From an interactive terminal at the repository root, connect using your existing production SSH key.

   ```sh
   ssh -t -i .deployment/azure-prod -o IdentitiesOnly=yes redletter@redletter.page redletter-admin
   ```

3. Press `4` for Models, then `o` for OpenRouter setup. Paste the key into the masked prompt and confirm. Press `v` to verify the credential using the provider's key metadata endpoint.

For one command that checks your SSH access, prompts privately, saves the key and verifies its metadata, run this from the repository root.

```sh
python3 ops/admin/setup-openrouter.py
```

The helper compares the server’s Ed25519 fingerprint with the production host key recorded during installation. Use `-i path/to/private-key` to supply another authorized identity. Use `--verify` to check the saved credential later.

The following equivalent commands work without the terminal interface. The key is read without echo and sent in a JSON request through SSH standard input.

```sh
python3 -c 'import getpass,json; print(json.dumps({"action":"openrouter_configure","key":getpass.getpass("OpenRouter API key: ")}))' |
  ssh -i .deployment/azure-prod -o IdentitiesOnly=yes redletter@redletter.page redletter-admin --json

printf '%s\n' '{"action":"openrouter_verify"}' |
  ssh -i .deployment/azure-prod -o IdentitiesOnly=yes redletter@redletter.page redletter-admin --json
```

The private administration action stores the key under `RED_LETTER_OPENROUTER_KEY` in the database's `admin_secrets` table, selects the fixed free profile and enables editorial model calls. The key travels through the authenticated console and is omitted from API outputs, settings values and audit history. Configuration refreshes within approximately five seconds. Existing database passwords and the publisher token are independent credentials.

Review the state after configuring the key.

```sh
printf '%s\n' '{"action":"overview"}' |
  ssh -i .deployment/azure-prod -o IdentitiesOnly=yes redletter@redletter.page redletter-admin --json
```

Inspect assignments, reviews and held editions in the Newsroom and Editions tabs. Production uses automatic verified publication. If you have switched to shadow mode for testing, enable publication again with the following command.

```sh
printf '%s\n' '{"action":"setting_set","key":"RED_LETTER_NEWSROOM_MODE","value":"publish"}' |
  ssh -i .deployment/azure-prod -o IdentitiesOnly=yes redletter@redletter.page redletter-admin --json
```

To stop editorial calls temporarily, set `RED_LETTER_MODEL_PAUSED` to `true` in Settings. `RED_LETTER_EMBEDDING_PAUSED` stops the local embedding and clustering loop independently. To rotate the OpenRouter key, repeat the setup command with the replacement key, verify it, then revoke the previous key in OpenRouter.

## Custom model providers

The Models tab also supports a `custom` profile for local or authorized hosted OpenAI-compatible endpoints. The editor, writer, validator and edition planner can each have their own URL, model and credential. A custom profile falls back to `RED_LETTER_SYNTHESIS_URL`, `RED_LETTER_SYNTHESIS_MODEL` and `RED_LETTER_SYNTHESIS_KEY` where matches are appropriate.

| Variable | Purpose |
| --- | --- |
| `RED_LETTER_MODEL_PROFILE` | `openrouter-gemini-free`, `openrouter-nemotron-free`, or `custom` |
| `RED_LETTER_OPENROUTER_KEY` | Dedicated credential for the fixed OpenRouter profile |
| `RED_LETTER_GEMINI_KEY` | Gemini writer and reviewer credential for the combined profile |
| `RED_LETTER_GEMINI_DAILY_CALLS` | Gemini daily attempt ceiling; at most 480 |
| `RED_LETTER_EDITOR_*`, `RED_LETTER_WRITER_*`, `RED_LETTER_VALIDATOR_*`, `RED_LETTER_EDITION_*` | Custom role's `URL`, `MODEL` and `KEY` |
| `RED_LETTER_EMBEDDING_MODEL` | `local/minilm-l6-v2` in the unified image, or a remote model identifier |
| `RED_LETTER_EMBEDDING_URL`, `RED_LETTER_EMBEDDING_KEY` | Custom embeddings endpoint and credential |
| `RED_LETTER_EMBEDDING_VERSION` | Remote vector-space version; change when the model changes |
| `RED_LETTER_MODEL_DAILY_CALLS` | Maximum editorial calls per day, subject to the selected profile's hard ceiling |
| `RED_LETTER_MODEL_TIMEOUT_SECONDS` | Per-request timeout |
| `RED_LETTER_LAYOUT_STRATEGY` | `priority` or `model` |

HTTPS is required for credentialed endpoints. Set `RED_LETTER_MODEL_ALLOW_HTTP=1` or `RED_LETTER_EMBEDDING_ALLOW_HTTP=1` for an explicitly permitted keyless local fixture endpoint. Provider credentials and custom instructions are live administration values that survive releases. Keep provider keys out of Git, shell arguments and project documentation.
