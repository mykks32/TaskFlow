---
paths:
  - "docker/**"
  - "infrastructure/**"
  - ".github/**"
  - "Makefile"
  - "env.example/**"
---

# Build, infra and CI

- The Dockerfile has no defaults: build args come from the `# Build` section of
  `env/shared.env` (template `env.example/shared.env`). Never put secrets in
  build args — they end up in image history.
- Compose: `compose.deps.yaml` + `compose.monitoring.yaml` (infra), `compose.yaml`
  (apps, needs deps). Run from the repo root with `--project-directory .`.
- A new service, port or env var must match everywhere it is listed:
  `env.example/` (incl. `BINS` in `shared.env`), `docker/compose.yaml`,
  `infrastructure/terraform/app/main.tf` `locals`, `SERVICES` in the `Makefile`,
  and the scan matrix in `.github/workflows/cd.yml`.
- CD builds once and promotes one image tag dev → stg → prod; nothing
  environment-specific may be baked into the image.
- Workflows authenticate to AWS with OIDC (`vars.*` role ARNs), not stored keys.
- Makefile recipe lines use tabs.
- Every image also ships `tools/healthcheck` (`/usr/local/bin/healthcheck`), used by
  the Compose healthchecks; the image has no shell or curl. New service in compose:
  add a `healthcheck` that calls it (HTTP `/health`, or TCP for gRPC).
- Third-party GitHub Actions are pinned to a commit SHA with a `# vX.Y.Z` comment
  (Dependabot updates both); never use a bare tag or branch.
- Validate: `make tf-check`, `docker compose ... config -q`, `make help`.
