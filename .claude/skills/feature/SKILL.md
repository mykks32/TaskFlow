---
name: feature
description: Orchestrate a TaskFlow feature end to end with the specialist agents — plan, approve, implement, test, review, verify. Use when the user asks to build a feature or change that spans services, contracts, migrations or infra.
argument-hint: <what to build>
disable-model-invocation: true
---

# /feature — orchestrated delivery

Request: **$ARGUMENTS**

You (the main session) are the orchestrator. You delegate to the agents in
`.claude/agents/`, pass context between them, and keep the user informed. Do not
write production code yourself unless a step is a one-line fix.

## 1. Plan
Delegate to **architect** with the request and anything relevant from this
conversation. Show the user its plan (Goal, Touches, Steps, Tests, Risks).

**Stop and ask the user to approve** the plan, and to answer its open questions.
Do not start implementing before they approve. If they change the plan, re-run
architect or adjust it yourself.

## 2. Implement
Run the plan's steps in order:
- Dependency order is: `contracts-designer` → `migration-writer` → `service-builder`
  (one call per service) → `devops`.
- If a gateway route, request/response body or error mapping changed, finish with
  `api-collection` to update `bruno/` (it can run in parallel with `devops`).
- Steps the plan marks parallel (e.g. two services that don't call each other):
  send them in **one message** so they run concurrently.
- Each agent starts with no memory of this conversation. Its prompt must include:
  the approved plan, its step, the exact files/modules, and the relevant outputs
  of earlier steps (e.g. the new proto messages, the new table columns).
- After each step, check its report. If it failed or deviated, fix the prompt and
  re-run that step before moving on.

## 3. Test
Delegate to **test-writer** with the plan's Tests section and the list of changed
files. Integration tests (`#[ignore]`) need `make stack` (infra + services); ask
the user before starting it.

## 4. Review
Run **code-reviewer** and **security-reviewer** in parallel (one message), both
on the working-tree diff, giving them the plan for intent.

- For each blocker/major/high/critical finding: send it to the agent that owns
  the file to fix, then re-run only the reviewer that raised it.
- At most **2** fix rounds. If findings remain, stop and show them to the user.
- Minor/low findings: list them for the user; don't loop on them.

## 5. Verify
Run yourself: `make fmt-check`, `make lint`, `make test`, and `make test-integration`
if the stack is running. If contracts changed,
`cargo check --workspace`. If infra changed, `make tf-check` and
`docker compose --project-directory . --env-file env/shared.env -f docker/compose.deps.yaml -f docker/compose.monitoring.yaml -f docker/compose.yaml config -q`.
Fix failures through the owning agent.

## 6. Report
Tell the user: what was built, files changed per area, tests added and their
results, review verdicts and any remaining minor findings, and anything not run
(e.g. integration tests without infra). Write the ADR if the plan had one (`docs/decisions/`, create it if missing).

Do not commit or push. Offer the `git-commit` skill.
