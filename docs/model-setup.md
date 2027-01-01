# Model setup

Production defaults to the `openrouter-gemini-free` profile. Nemotron on
OpenRouter handles commissioning. Gemini 3.5 Flash-Lite handles writing and
independent review. The default edition layout is deterministic and embeddings
run locally. The `openrouter-nemotron-free` profile remains available for
all editorial roles.

## Set credentials

After deploying and bootstrapping Pager, use the workstation terminal.

```sh
red-letter-pager secret rotate openrouter
red-letter-pager secret rotate gemini
red-letter-pager secret verify openrouter
red-letter-pager secret verify gemini
red-letter-pager config show RED_LETTER_MODEL_PROFILE
```

Enter each key at the hidden prompt. The server verifies the key before
activation and records a version reference. Do not paste keys into chat,
shell arguments or configuration files. Rotation does not change the profile
or pause settings. See [Pager](pager.md) for version history and rollback.

## Free-tier safeguards

OpenRouter requests use the free Nemotron route with zero maximum provider
prices and fallback disabled. The application caps OpenRouter attempts at
48 per day and 18 per minute, with separate editor limits. Gemini requests
use the fixed model without search or other paid tools. The application caps
Gemini attempts at 480 per Pacific day and 12 per minute. The configured
limits can be lowered in Pager.

Check the actual quotas and billing state in
[Google AI Studio](https://aistudio.google.com/rate-limit) and
[OpenRouter](https://openrouter.ai/docs/api/reference/limits). The provider
may change limits or availability. Other clients using the same project
consume its quota. Keep the Google project on the free tier without billing
enabled unless the owner approves spending. The inference endpoint cannot
verify billing status. Free-tier data handling terms also apply to the
material sent to each provider.

The system records request outcomes and available token usage. It defers
rate-limited requests and retains bounded job attempts. A 100-story edition
depends on independent eligible reporting, successful review and provider
capacity. The target does not guarantee 100 published stories.

## Pause a role

```sh
red-letter-pager config edit RED_LETTER_WRITER_PAUSED
red-letter-pager config edit RED_LETTER_VALIDATOR_PAUSED
red-letter-pager config edit RED_LETTER_EDITOR_PAUSED
red-letter-pager config edit RED_LETTER_MODEL_PAUSED
```

Enter a JSON boolean at the prompt. Polling and local embeddings have
separate controls. Use `analytics status` and `edition explain` to inspect
the impact of a pause or quota limit.
