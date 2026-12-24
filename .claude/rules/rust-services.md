---
paths:
  - "apps/**/*.rs"
  - "crates/**/*.rs"
  - "tools/**/*.rs"
---

# Rust code in apps/, crates/ and tools/

- Service layout (every app follows it):
  - `src/main.rs` — thin: `config::load()`, `observability::init()`, then call the lib.
  - `src/lib.rs` — module declarations + `pub async fn run()` (all wiring), so `tests/` can build the app.
  - `src/state.rs` — shared handler state (clients, connections), when the service has any.
  - `src/common/` — service-wide pieces: `error.rs`, middleware, shared DTOs; only when needed.
  - `src/modules/<feature>/` — `controller.rs` (transport: HTTP/gRPC/WS) or
    `consumer.rs` (RabbitMQ) → `service.rs` (logic) → `repository.rs` (SQLx/Redis),
    plus `entity.rs` (DB rows) and `dto.rs` (request/response bodies).
    Only create the files a feature needs. Exception: a gRPC service implements one tonic
    trait, so task-service has a single `modules/grpc/controller.rs` for projects and tasks,
    and `modules/events/` for publishing; that is the pattern for gRPC services.
  - `<file>_tests.rs` — unit tests for `<file>.rs`, declared at its end with
    `#[cfg(test)] #[path = "<file>_tests.rs"] mod tests;`. Never inline `mod tests { }`.
  - `tests/` — integration tests against real infra, marked `#[ignore]`.
  Keep logic out of controllers and SQL out of services.
- `crates/` holds libraries only; helper binaries go in `tools/`.
- Errors: return `common::Result<T>` / `common::AppError` from services; map to
  HTTP or `tonic::Status` only at the controller. No `unwrap()`/`expect()` outside
  tests and `main` startup.
- HTTP responses use the envelope in `common::response` (`{ data, error }`;
  `{ data, meta, links }` for cursor-paginated lists).
- Config only via `config::load()` / `config::env()`; a new env var also goes in
  `env.example/<svc>.env` and in `infrastructure/terraform/app/main.tf` `locals`
  (`common_env`, or `service_secrets` if secret).
- Logging via `tracing` (set up by `observability::init()`); never log tokens,
  passwords or full request bodies.
- Dependencies: add to root `[workspace.dependencies]`, use `<dep>.workspace = true`.
- Other services' data: call their gRPC API or consume an event — never their DB.
- Before finishing: `cargo check -p <crate>` and `cargo clippy -p <crate> --all-targets`.
