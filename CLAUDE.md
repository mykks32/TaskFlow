# TaskFlow

Rust microservices monorepo (Cargo workspace, edition 2024, resolver 3).
See `README.md` for full setup/usage; this file is the quick map for agents.

## Services (`apps/*`)

- `api-gateway` — Axum HTTP entrypoint; proxies to gRPC services.
- `user-service` — Axum + gRPC. Users, Auth, JWT.
- `task-service` — Axum + gRPC. Projects, Tasks, Assignments.
- `realtime-service` — WebSocket. Rooms, Presence, Broadcasting.
- `notification-worker` — Async worker. Consumes task events.

## Shared crates (`crates/*`)

- `common` — `Result`/`AppError`, HTTP response envelope (`common::response`).
- `config` — `load()`, `env()`, `env_or()`.
- `contracts` — gRPC defs (generated from `proto/`) as `contracts::{user,task}::v1`; event payloads + `routing_key`.
- `observability` — `init()` tracing setup.
- `messaging` — RabbitMQ `connect()`.

`tools/healthcheck` — container healthcheck probe copied into every image.
Every service: thin `main.rs` → `lib.rs` → `src/modules/<feature>/{controller|consumer,service,repository}.rs`
(see `.claude/rules/rust-services.md`).

## Infra

PostgreSQL · Redis · RabbitMQ · Prometheus · Loki · Alloy · Grafana — via `docker/compose.deps.yaml` + `compose.monitoring.yaml` (apps: `compose.yaml`)
(`make up`). Events: `TaskCreated`, `TaskUpdated`, `TaskAssigned`.

AWS: Terraform in `infrastructure/terraform/` (`bootstrap/` once, `app/` per env
dev|stg|prod) → ECS Fargate, RDS per service, ElastiCache, Amazon MQ, AMP.
CD (`cd.yml`) promotes one image tag dev → stg → prod. New service, port or env
var? Update `locals` in `infrastructure/terraform/app/main.tf` to match.

## Conventions

- Add deps to root `[workspace.dependencies]`; reference with `<dep>.workspace = true`.
- Services boot with `config::load()` + `observability::init()`, return `anyhow::Result<()>`.
- gRPC changes go in `crates/contracts/proto/` (needs `protoc`).
- Migrations: `apps/<service>/migrations/NNNN_<name>.sql`, forward-only (DB per service).
- Config/secrets from env only: real files in `env/` (gitignored), templates in `env.example/`. Each service loads `env/shared.env` + `env/<service>.env`.
- Commits: Conventional Commits, grouped, no attribution trailers (`.claude/skills/git-commit`).

## Common commands

`make help` lists all. Key: `make up/down` (infra only), `make stack` (infra + all
services), `make build`, `make check`, `make lint`, `make test`, `make test-integration`
(needs `make stack`), `make test-known-bugs`, `make migrate APP=<svc>`, `make image APP=<svc>`.
Build needs `protoc` (`brew install protobuf`).

## Agent orchestration (`.claude/`)

The main session orchestrates; specialists do the work.

- `/feature <what>` — architect plans → **user approves** → implementers
  (contracts → migrations → services → devops / api-collection; independent steps in
  parallel) → test-writer → code-reviewer + security-reviewer in parallel (≤2 fix
  rounds) → `make lint test` → report. `/bugfix <bug>` — failing test first, then fix + review.
- Agents (`agents/`): plan — `architect` (no Edit/Write tools); build — `contracts-designer`,
  `migration-writer`, `service-builder`, `devops`, `api-collection` (bruno/); verify — `test-writer`,
  `code-reviewer`, `security-reviewer` (no Edit/Write tools; Bash is limited by instruction).
- Rules (`rules/`) load by path: `rust-services`, `contracts`, `migrations`,
  `infra`, `bruno`; `security` always.
- Subagents start without this conversation: give each the plan, its step,
  exact files, and outputs of earlier steps.
