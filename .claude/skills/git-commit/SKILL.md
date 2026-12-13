---
name: git-commit
description: Create a git commit using Conventional Commits style. Use when the user asks to commit staged or working-tree changes.
---

# git-commit

Commit changes using **Conventional Commits**.

## Steps

1. Run `git status` and `git diff` (and `git diff --staged`) to see what changed.
2. **Group related changes** — don't lump everything into one commit. Split the
   working tree into separate logical commits, one per concern/service. Stage each
   group with `git add <paths>` and commit it before staging the next.
   - e.g. a change touching `user-service` and `task-service` becomes two commits.
   - unrelated changes (a fix + a docs update) become separate commits.
3. Write a commit message for each group in the format below.
4. Commit each group with `git commit -m "<message>"`.
5. Do **not** push unless the user asks.
6. Do **not** add any `Co-Authored-By`, `Generated with`, or other attribution trailers. Keep the message to just the Conventional Commit line.

## Format

```
<type>(<scope>): <short summary>
```

- Lowercase summary, imperative mood, no trailing period.
- `scope` is optional (the service or area, e.g. `user`, `task`, `realtime`).

### Types

- `feat` — new feature
- `fix` — bug fix
- `refactor` — code change that is neither a feature nor a fix
- `docs` — documentation only
- `chore` — tooling, config, deps
- `revert` — revert a previous commit

### Examples

```
feat(user): add JWT refresh endpoint
fix(task): prevent duplicate assignments
chore: add readme and gitignore
docs(realtime): document presence events
```
