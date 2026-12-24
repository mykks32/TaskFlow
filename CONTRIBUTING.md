# Contributing to TaskFlow

## Prerequisites

- Rust 1.100.1, pinned in `rust-toolchain.toml` (rustup installs it automatically; with Homebrew, match the version)
- Docker
- `make setup` installs the rest (`protoc`, `sqlx-cli`)

## Dev loop

```bash
make setup                      # one-time: protoc + sqlx-cli
cp -r env.example env           # local env files (gitignored)
make up                         # Postgres, Redis, RabbitMQ, Prometheus, Grafana, Loki, Alloy
make migrate-all                # apply migrations
make run APP=user-service       # run one service  (or: make run-all)
```

Full stack in Docker: `make stack`. Stop everything: `make down`.

## Layout

- `apps/*` — the five services. Each one has the same shape:

  ```
  src/main.rs                     thin: load config, init tracing, call the lib
  src/lib.rs                      run(): all wiring; integration tests use the lib too
  src/state.rs                    shared handler state, when the service has any
  src/common/                     error.rs, middleware, shared DTOs (when needed)
  src/modules/<feature>/          controller.rs | consumer.rs → service.rs → repository.rs,
                                  entity.rs (DB rows), dto.rs (request/response bodies)
  tests/                          integration tests (#[ignore], need `make up`)
  migrations/                     SQL, data-owning services only
  ```

  gRPC services implement one tonic trait, so `task-service` keeps a single
  `modules/grpc/controller.rs` for projects and tasks, plus `modules/events/` for publishing.

- `crates/*` — shared libs: `common` (errors + response envelope), `config`,
  `contracts` (gRPC + events), `observability`, `messaging`.
- `tools/*` — helper binaries shipped in the images (`healthcheck`, the container probe).
- `docker/`, `infrastructure/`, `env/` + `env.example/`, `bruno/`.

## Conventions

- **Commits:** Conventional Commits (`feat(scope):`, `fix:`, `chore:`, `docs:`,
  `test:`, `ci:`), grouped by concern, no attribution trailers.
- **Dependencies:** declare versions once in the root `[workspace.dependencies]`;
  reference from crates with `<dep>.workspace = true`.
- **Config/secrets:** env only — real values in `env/` (gitignored), templates in
  `env.example/`. Never hardcode secrets.
- **HTTP responses:** use the shared envelope in `common::response`
  (`{ data, error }`, and `{ data, meta, links }` for cursor-paginated lists).
- **gRPC:** edit `crates/contracts/proto/*.proto`; types regenerate on build.

## Tests

- Unit tests live in a sibling file: `service.rs` is tested by `service_tests.rs`, which
  `service.rs` declares at its end. It is still a child module, so it can reach private
  functions, and `#[cfg(test)]` keeps it out of the binary:

  ```rust
  #[cfg(test)]
  #[path = "service_tests.rs"]
  mod tests;
  ```
- Integration tests live in `apps/<svc>/tests/` and use only the crate's public API.
  Ones that need real infra are `#[ignore]`d so `cargo test` stays fast and offline.
- `known_bug_*` tests assert the correct behaviour of an open bug. Fixing the bug makes
  the test pass; then drop the prefix and the `bug:` ignore reason.

```bash
make test               # unit tests + in-process integration tests (no infra needed)
make stack              # infra + all services, needed by the two targets below
make test-integration   # tests against real Postgres/Redis/RabbitMQ and the running services
make test-known-bugs    # tests for open bugs; they fail until each bug is fixed
make test-api           # run the Bruno API collection (bruno/) against the gateway
```

## Before you push

```bash
make fmt         # or: cargo fmt --all
make lint        # cargo clippy --workspace --all-targets  (keep it warning-free)
make test
```

CI (`.github/workflows/ci.yml`) runs fmt + clippy + unit tests, and a separate
job runs the integration tests against real Postgres/Redis/RabbitMQ. Keep both
green.

## Docker images

- One `docker/Dockerfile` builds every service (`make image APP=<svc>`). It has
  no defaults: the builder/runtime images, apt packages, `PROFILE`, `BINS` and
  `RUN_USER` come from the `# Build` section of `env/shared.env`. A missing
  value fails the build.
- CD builds each image **once** (release) and promotes the same tag
  dev → stg → prod. Never put environment-specific values or secrets in build
  args; runtime config comes from ECS (Terraform `locals`) and Secrets Manager.
- Existing `env/shared.env` from before the `# Build` section? Copy that section from
  `env.example/shared.env`; `make stack/down/ps/image` tell you if it's missing.
- Upgrading Rust or the runtime image: edit `BUILDER_IMAGE` / `RUNTIME_IMAGE` in
  `env.example/shared.env` and your `env/shared.env`. Dependabot cannot see
  these; it does bump the images in `docker/compose*.yaml`.
- Local ports bind to `127.0.0.1` (`BIND_ADDRESS`), because the dev services
  use default passwords.

## Working with Claude Code

The repo ships an agent setup in `.claude/` (summary in `CLAUDE.md`):

| Command | What happens |
|---|---|
| `/feature <what>` | `architect` plans → you approve → specialist agents implement (contracts → migrations → services → devops) → `test-writer` → `code-reviewer` + `security-reviewer` → `make lint test` → report |
| `/bugfix <bug>` | failing test first → fix by the owning agent → review → verify |
| `git-commit` skill | grouped Conventional Commits, no attribution trailers |

- Agents live in `.claude/agents/`, path-scoped rules in `.claude/rules/`, and
  the permission allowlist (exact check/lint/test and git status/diff/log commands) in
  `.claude/settings.json`.
- Nothing commits or pushes on its own; review the diff as you would any PR.
- Changing a convention? Update the matching rule in `.claude/rules/` in the
  same PR so agents follow it.
