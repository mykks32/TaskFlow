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

- `common` — `Result`/`AppError`.
- `config` — `load()`, `env()`, `env_or()`.
- `contracts` — gRPC defs (generated from `proto/`) as `contracts::{user,task}::v1`; event payloads + `routing_key`.
- `observability` — `init()` tracing setup.
- `messaging` — RabbitMQ `connect()`.

## Infra

PostgreSQL · Redis · RabbitMQ · Prometheus · Grafana — via `docker/docker-compose.yml`
(`make up`). Events: `TaskCreated`, `TaskUpdated`, `TaskAssigned`.

## Conventions

- Add deps to root `[workspace.dependencies]`; reference with `<dep>.workspace = true`.
- Services boot with `config::load()` + `observability::init()`, return `anyhow::Result<()>`.
- gRPC changes go in `crates/contracts/proto/` (needs `protoc`).
- Migrations: `apps/<service>/migrations/NNNN_<name>.sql`, forward-only (DB per service).
- Config/secrets from env only: real files in `env/` (gitignored), templates in `env.example/`. Each service loads `env/shared.env` + `env/<service>.env`.
- Commits: Conventional Commits, grouped, no attribution trailers (`.claude/skills/git-commit`).

## Common commands

`make help` lists all. Key: `make up/down`, `make build`, `make check`, `make lint`,
`make test`, `make migrate APP=<svc>`, `make image APP=<svc>`.
Build needs `protoc` (`brew install protobuf`).

## Agents (`.claude/agents/`)

`service-builder` · `contracts-designer` · `migration-writer` · `devops`.
