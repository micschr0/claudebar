# OpenWiki Operations

How the generated `openwiki/` wiki is refreshed here, and what goes wrong.

## OpenRouter is off limits

No OpenRouter calls, no credits to top up, no `OPENROUTER_API_KEY` repository secret, and no asking for OpenAI or OpenRouter models. Work runs on the runtime's own model. Regeneration is an agent's local job, not CI's. The account that funded the one full regeneration is empty — 110 USD of credit, 0.07 left — so a rerun on OpenRouter is not merely unwanted but impossible.

## A 402 can look like a planner bug

openwiki 0.9.0, the version installed here, reported nothing but

```
Repository planning worker exited without submit_plan
```

from `dist/agent/repository-runner.js` when the provider answered HTTP 402 `in_flight_budget_exhausted`. Check the provider's balance and quota before diagnosing the planner.

## `--init` versus `--update`

`--init` replaces the generated wiki and preserves `openwiki/INSTRUCTIONS.md`, the user-authored brief (this repo has none). `--update` limits itself to pages whose sources moved and reads the git head recorded in `openwiki/.last-update.json`; the scheduled workflow fetches full history for exactly that diff.

Observed once, so an anecdote rather than a rule: after a killed run, `--update` did not resume it, while `--init` got past planning.

## Cost and time budget

Regenerating this wiki — 22 pages, `deepseek/deepseek-v4-flash-0731` over OpenRouter — was billed at 15.48 USD, about 0.70 USD per delivered page. Three passes were paid along the way: a one-hour shell timeout killed the first attempt, and `--init` redid everything from scratch. Give a generation command a timeout well above an hour, and do not kill it mid-run.

## The scheduled workflow generates nothing

`.github/workflows/openwiki-update.yml` stays green without producing a page: the repository has no `OPENROUTER_API_KEY`, so its guard step sets `enabled=false` and every real step is skipped. PR #249 turns that skip into a warning and PR #250 hands the npm pins to Renovate; neither gives the job a model. With OpenRouter off limits the job cannot generate pages at all.

## No local model endpoint

openwiki can target any OpenAI-compatible endpoint (`OPENWIKI_PROVIDER=openai-compatible`, `OPENAI_COMPATIBLE_BASE_URL`, plus `OPENAI_COMPATIBLE_API_KEY` when the endpoint wants a key), but this machine has neither a local endpoint nor an exposed credential for the runtime's model, so the CLI cannot be pointed at a local model today and no regeneration is possible until it can.
