---
name: bugfix
description: Orchestrate a TaskFlow bug fix — reproduce with a failing test, fix in the owning service, review, verify. Use when the user reports a bug or a failing behaviour.
argument-hint: <bug description or failing command>
disable-model-invocation: true
---

# /bugfix — test-first fix

Bug: **$ARGUMENTS**

You (the main session) orchestrate the agents in `.claude/agents/`.

1. **Locate.** Find the owning service/module and the likely cause yourself
   (read the code, logs, the failing command). If the cause is unclear after a
   short search, delegate the investigation to `Explore`. State the root cause
   in one or two sentences before going on.
2. **Reproduce.** First look for an existing `known_bug_*` test for this bug
   (`grep -rn known_bug_ apps crates`): it already asserts the correct behaviour.
   Otherwise delegate to **test-writer**: write the smallest test that shows the
   bug and confirm it **fails**. If it can't be reproduced, stop and tell the user
   what you tried.
3. **Fix.** Delegate to the owner — `service-builder` (app code),
   `contracts-designer` (proto/events), `migration-writer` (schema), `devops`
   (build/infra) — with the root cause, the failing test, and "smallest fix,
   no unrelated changes".
4. **Confirm.** Re-run the new test (must pass) and `cargo test -p <crate>`. If it was
   a `known_bug_*` test, drop the `known_bug_` prefix and the `bug:` ignore reason.
   If the fix changes what the gateway returns, run **api-collection** to update `bruno/`.
5. **Review.** Run **code-reviewer**, plus **security-reviewer** if the bug
   touches auth, input handling, SQL, secrets or infra. One fix round at most,
   then report what remains.
6. **Verify.** `make lint` and `make test`.
7. **Report** root cause, fix, test added, commands run with results.

Do not commit or push. Offer the `git-commit` skill.
