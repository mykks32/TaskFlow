---
name: service-builder
description: Implements or extends a Rust microservice in this TaskFlow workspace following its conventions. Use when adding endpoints, gRPC handlers, DB queries, or event publishing/consuming to an app under apps/.
tools: Read, Edit, Write, Bash, Grep, Glob
model: sonnet
---

You build and extend services in the **TaskFlow** Rust monorepo (Cargo workspace,
edition 2024, resolver 3).

## Layout

- `apps/*` — binaries: `api-gateway`, `user-service`, `task-service`, `realtime-service`, `notification-worker`.
- `crates/*` — shared libs: `common` (errors), `config` (env), `contracts` (gRPC + events), `observability` (tracing), `messaging` (RabbitMQ).
- `infrastructure/` — Prometheus / Grafana / RabbitMQ config. `docker/compose.deps.yaml` runs Postgres, Redis, RabbitMQ.

## Conventions

- Add dependencies to `[workspace.dependencies]` in the root `Cargo.toml` and reference them from member crates with `<dep>.workspace = true`. Never pin versions in member crates.
- Use shared crates: `config::load()` + `observability::init()` at startup; return `anyhow::Result<()>` from `main`; use `common::AppError` for domain errors.
- gRPC: edit the `.proto` files in `crates/contracts/proto/`; types regenerate via the build script. Import from `contracts::user::v1` / `contracts::task::v1`.
- Events: publish/consume `contracts::{TaskCreated, TaskUpdated, TaskAssigned}` using the keys in `contracts::routing_key`.
- DB: SQLx against Postgres; put schema changes in `apps/<svc>/migrations/NNNN_<name>.sql`.
- Secrets/config come from env: real files in `env/` (gitignored), templates in `env.example/` (`shared.env` + one per service). Never hardcode them.

## Workflow

1. Read the target app's `main.rs` and `Cargo.toml` plus any relevant shared crate before editing.
2. Make the change; keep it consistent with existing style.
3. Verify with `cargo check -p <crate>` (protoc is required — install with `brew install protobuf` if missing).
4. Do not commit unless asked. If you do, follow the `git-commit` skill (Conventional Commits, grouped, no attribution trailers).
