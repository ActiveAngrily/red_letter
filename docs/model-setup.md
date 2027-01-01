# Model setup

The production `gemini-free` profile connects directly to the Gemini API.
Commissioning uses Gemini 3.8 Flash. Writing, independent review and optional
edition layout use Gemini 3.5 Flash-Lite. The editor falls back to 3.5 Flash-Lite
and then to 3.1 Flash-Lite. Other roles fall back directly to 3.1 Flash-Lite.
Fallbacks apply when a quota, transient availability or connection error prevents
a request. Each model is attempted at most once per call. Authentication errors and explicit pauses
do not trigger a second provider request.

The old profile names are accepted during rollout and resolve to the Gemini
profile. OpenRouter is no longer an operational route. Historical call records
and encrypted credential backups remain readable for audit and recovery.

## Manage the credential

Use Pager from the workstation. The key is entered at a hidden prompt and
verified against model metadata before activation.

```sh
./ops/pager/red-letter-pager --host redletter@redletter.page --identity .deployment/azure-prod secret verify gemini
./ops/pager/red-letter-pager --host redletter@redletter.page --identity .deployment/azure-prod secret rotate gemini
./ops/pager/red-letter-pager --host redletter@redletter.page --identity .deployment/azure-prod config show RED_LETTER_MODEL_PROFILE
```

Rotate only when needed. Keep the key out of chat, shell arguments and files.
Use a dedicated Google AI Studio project with billing disabled unless spending
has been approved. Model metadata cannot establish billing status. No search
or paid tools are enabled by the built-in profile.

## Quotas and operation

The application caps 3.8 Flash at 18 requests per Pacific day and 4 per minute.
Each Lite model is capped at 480 per Pacific day and 12 per minute, with a
half-day budget of half its daily allowance. A lower
`RED_LETTER_GEMINI_DAILY_CALLS` setting applies to each Lite model. Attempts
are recorded by actual model, including fallbacks. Google applies quotas per
project and model, and also enforces input-token limits. Check
[AI Studio](https://aistudio.google.com/rate-limit) for the current limits.

Provider retry windows are respected. A fallback can change editorial quality,
so review accepted outputs and model lineage in Pager analytics. The existing
100-story target depends on source availability, reviews and available quota.

## Pause a role

```sh
./ops/pager/red-letter-pager config edit RED_LETTER_WRITER_PAUSED
./ops/pager/red-letter-pager config edit RED_LETTER_VALIDATOR_PAUSED
./ops/pager/red-letter-pager config edit RED_LETTER_EDITOR_PAUSED
./ops/pager/red-letter-pager config edit RED_LETTER_MODEL_PAUSED
```

Enter a JSON boolean at the prompt. Polling and local embeddings have separate
controls. Use `analytics status` and `edition explain` to inspect pipeline state.
