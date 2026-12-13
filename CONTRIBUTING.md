# Contributing to TaskFlow

## Prerequisites

- Rust 1.85+ (edition 2024) — `brew install rust`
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

- `apps/*` — the five services (binary crates), each in NestJS-style modules:
  `controller` (transport) → `service` (business logic) → `repository` (data),
  plus `common/error.rs`.
- `crates/*` — shared libs: `common` (errors + response envelope), `config`,
  `contracts` (gRPC + events), `observability`, `messaging`.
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

```bash
cargo test --workspace                  # unit tests (no infra needed)
make up                                 # integration tests need live infra
cargo test --workspace -- --ignored     # end-to-end gRPC/WS flows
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
