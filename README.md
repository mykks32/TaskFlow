# TaskFlow

A task-management backend built as a **Rust microservices monorepo** (Cargo
workspace, edition 2024).

## Architecture

| Service | Kind | Responsibility |
|---|---|---|
| `api-gateway` | Axum (HTTP) | Public entrypoint; proxies to gRPC services |
| `user-service` | Axum + gRPC | Users, Auth, JWT |
| `task-service` | Axum + gRPC | Projects, Tasks, Assignments |
| `realtime-service` | WebSocket | Rooms, Presence, Broadcasting |
| `notification-worker` | Async worker | Events, Notifications, Retries |

**Infrastructure:** PostgreSQL (persistent data) · Redis (cache / pub-sub / presence) ·
RabbitMQ (events: `TaskCreated`, `TaskUpdated`, `TaskAssigned`).

```
                      REST :8080
  client ───────────▶ api-gateway ──gRPC──┬──▶ user-service ──▶ Postgres (taskflow_users)
                                           │
                                           └──▶ task-service ──▶ Postgres (taskflow_tasks)
                                                      │
                                                      │ publishes TaskCreated/Updated/Assigned
                                                      ▼
                                                   RabbitMQ ──▶ notification-worker
  client ──WebSocket :8082──▶ realtime-service ──▶ Redis (pub/sub + presence)

  observability:  services ─/metrics▶ Prometheus ─▶ Grafana
                  stdout(JSON) ─▶ Alloy ─▶ Loki ─▶ Grafana
```

## Repository layout

```
apps/        # binary crates (the 5 services above)
crates/      # shared libraries
  common         — Result/AppError types
  config         — env loading (load / env / env_or)
  contracts      — gRPC defs (generated from proto/) + event payloads
  observability  — tracing/logging init
  messaging      — RabbitMQ connection helpers
infrastructure/  # Prometheus, Grafana, RabbitMQ, Postgres init config
docker/          # Dockerfile (multi-stage) + docker-compose.yml
env/             # real env files (gitignored): shared.env + one per service
env.example/     # committed env templates
.github/         # CI + dev/staging/prod deploy workflows
Makefile         # task runner (see `make help`)
```

## Prerequisites

- **Rust** 1.85+ (edition 2024) — `brew install rust`
- **Docker** (local infra)
- **protoc** + **sqlx-cli** — installed for you by `make setup`

## Getting started

```bash
# 1. Install tooling (protoc, sqlx-cli) — one-time
make setup

# 2. Configure environment (copy the templates, then tweak)
cp -r env.example env         # env/ holds shared.env + one file per service

# 3. Start infrastructure (Postgres, Redis, RabbitMQ, Prometheus, Grafana)
make up
make ps                       # wait until containers are healthy

# 4. Apply database migrations
make migrate-all              # or: make migrate APP=user-service

# 5. Build everything
make build

# 6. Run a service (loads env/shared.env + env/<service>.env automatically)
make run APP=user-service
```

> **Note:** the services are currently scaffolds — each logs `<service> starting`
> and exits. HTTP/gRPC servers and handlers are the next layer of work.

Infra UIs once `make up` is running:

| Service | URL | Default creds |
|---|---|---|
| RabbitMQ management | http://localhost:15672 | `taskflow` / `taskflow` |
| Grafana | http://localhost:3000 | `admin` / `admin` |
| Prometheus | http://localhost:9090 | — |

## Everyday commands (`make help`)

```
make setup                             # install protoc + sqlx-cli
make up / down / restart / logs / ps   # manage local infra
make stack                             # build + run infra AND all services in Docker
make build                             # cargo build --release --workspace
make check                             # type-check
make fmt / fmt-check                   # format / verify formatting
make lint                              # clippy
make test                              # run tests
make run     APP=<service>             # run a single service
make run-all                           # run every service concurrently
make migrate APP=<service>             # run that service's sqlx migrations
make migrate-all                       # migrate all data-owning services
make image   APP=<service>             # build its Docker image
```

## HTTP API & response format

The **api-gateway** exposes the public REST API (proxying to the gRPC services)
and every response uses one envelope (defined in `crates/common/response.rs`):

```jsonc
// single resource
{ "data": { … }, "error": null }
// error
{ "data": null, "error": { "status": "NOT_FOUND", "message": "user not found" } }
```

HTTP status codes map from the backend gRPC `Status` (e.g. `ALREADY_EXISTS`→409,
`UNAUTHENTICATED`→401, `NOT_FOUND`→404, `INVALID_ARGUMENT`→400).

**Pagination** (list endpoints) follows the cursor-based
[`@mykks32/pagination-cursor`](https://github.com/mykks32/pagination.crux)
standard — `{ data, meta, links }`:

```jsonc
{
  "data": [ … ],
  "meta":  { "count": 135, "hasNextPage": true, "hasPreviousPage": false,
             "startCursor": "…", "endCursor": "…" },
  "links": { "self": "…", "previous": null, "next": "…" }
}
```

Query params: `first` / `last` (page size), `after` / `before` (cursor),
`search`, `sort`, `order` (`asc`/`desc`), `include` / `exclude`.

Current endpoints:

| Method | Path | Body |
|--------|------|------|
| POST | `/auth/register` | `{ email, name, password }` |
| POST | `/auth/login` | `{ email, password }` |
| POST | `/auth/verify` | `{ token }` |
| GET | `/users/:id` | — |
| POST | `/projects` | `{ name, owner_id }` |
| POST | `/projects/:id/tasks` | `{ title, description, created_by }` |
| GET | `/projects/:id/tasks?first=&after=` | — (cursor-paginated `{data,meta,links}`) |
| PATCH | `/tasks/:id` | `{ title, description, status, updated_by }` |
| POST | `/tasks/:id/assign` | `{ assignee_id, assigned_by }` |

## Realtime (WebSocket)

`realtime-service` exposes a WebSocket at `ws://localhost:8082/ws?room=<name>`.
Text messages are broadcast to every client in the room via **Redis pub/sub**
(channel `room:<name>`), so it scales across instances. Presence is tracked in a
Redis set (`presence:<name>`, TTL `PRESENCE_TTL_SECS`); join/leave control
messages carry the current member count.

Bruno doesn't speak WebSocket, so test it with a WS client — e.g. `wscat`:

```bash
npm i -g wscat
wscat -c "ws://localhost:8082/ws?room=demo"     # run in two terminals; messages relay between them
```

…or from a browser console:

```js
const ws = new WebSocket("ws://localhost:8082/ws?room=demo");
ws.onmessage = (e) => console.log(e.data);   // presence + broadcast messages
ws.onopen = () => ws.send("hello");
```

(An automated two-client broadcast test lives in `apps/realtime-service/tests/`.)

## Observability

- **Logs** — services log via `tracing`; the gateway logs one structured line
  per request (method, path, status, latency, `request_id`). In Docker, services
  emit JSON (`LOG_FORMAT=json`); **Grafana Alloy** tails the container logs and
  ships them to **Loki**, searchable in Grafana → Explore → Loki (filter by
  `service`, `status`, `request_id`). Locally, logs are human-readable on stdout.
- **Request id** — the gateway generates/propagates `X-Request-Id` and echoes
  `requestId` in every JSON body for end-to-end correlation.
- **Metrics** — the gateway exposes Prometheus metrics at `/metrics`
  (`http_requests_total`, `http_request_duration_seconds`). Prometheus
  (http://localhost:9090) scrapes it; Grafana (http://localhost:3000)
  auto-provisions the **"TaskFlow · API Gateway"** dashboard (request rate,
  status breakdown, p95 latency).

## gRPC contracts

Service/message definitions live in `crates/contracts/proto/*.proto` and are
compiled by `crates/contracts/build.rs` (tonic-build) into
`contracts::user::v1` / `contracts::task::v1` (both client and server).

To change a contract: edit the `.proto`, then (for a brand-new file) register it
in `build.rs` and re-export it in `crates/contracts/src/lib.rs`. `protoc` must be
installed.

## Database migrations

Each data-owning service has **its own database** (`taskflow_users`,
`taskflow_tasks`), created on first boot by
`infrastructure/postgres/initdb/`. This keeps each service's migration history
independent.

SQLx migrations live per service under `apps/<service>/migrations/NNNN_<name>.sql`.
Run them with `make migrate APP=<service>` (or `make migrate-all`); the Makefile
sources `env/shared.env` + `env/<service>.env` and uses that service's
`*_DATABASE_URL`. Never edit an applied migration — add a new, higher-numbered file.

> If you change the init script, recreate the volume so it re-runs:
> `docker compose --project-directory . -f docker/docker-compose.yml down -v && make up`.

## Docker

One multi-stage `docker/Dockerfile` builds any service, selected by build arg:

```bash
docker build -f docker/Dockerfile --build-arg APP=user-service -t taskflow/user-service .
# or: make image APP=user-service
```

Local infra is `docker/docker-compose.yml`. Run it anchored at the repo root
(the Makefile does this for you):

```bash
docker compose --project-directory . -f docker/docker-compose.yml --env-file env/shared.env up -d
```

### Running the services in Docker

The app services live behind the `apps` compose profile, so `make up` stays
infra-only. To build and run **everything** (infra + all five services) in Docker:

```bash
make stack
# equivalent to:
docker compose --project-directory . -f docker/docker-compose.yml --env-file env/shared.env \
  --profile apps up -d --build
```

Each service is built from `docker/Dockerfile` (via `APP` build-arg) and reaches
infra by container hostname (`postgres`, `redis`, `rabbitmq`). `make down` stops
everything. Published ports: api-gateway `8080`, realtime `8081`, user/task gRPC
`50051`/`50052`.

## CI / CD

**CI** (`.github/workflows/ci.yml`) runs on every push/PR:
- `check` — install protoc → `cargo fmt --check` → `cargo clippy` → `cargo test`
- `integration` — spins up Postgres/Redis/RabbitMQ service containers, creates
  the per-service databases, and runs the `--ignored` end-to-end tests
  (user/task gRPC flows + realtime WebSocket broadcast).

**Deploy** builds all five images and pushes them to **GHCR**
(`ghcr.io/<owner>/<repo>/<service>`), then runs an environment-scoped deploy:

| Workflow | Trigger | Environment |
|---|---|---|
| `deploy-dev.yml` | push to `main` | `dev` |
| `deploy-staging.yml` | push to `staging` | `staging` |
| `deploy-prod.yml` | tag `v*` | `prod` |

Each binds to a GitHub Environment, so add required-reviewer protection and
per-environment secrets there. The deploy step itself is a `TODO` placeholder —
wire it to your target (kubectl / helm / ssh / ECS).

## Conventions

- **Commits:** Conventional Commits (`feat(scope):`, `fix:`, `chore:`, `docs:`),
  grouped by concern, no attribution trailers. See `.claude/skills/git-commit`.
- **Dependencies:** declared once in the root `[workspace.dependencies]` and
  referenced from member crates with `<dep>.workspace = true`.
- **Config/secrets:** env only. `env/` holds the real files (`shared.env` + one per
  service) and is gitignored; `env.example/` holds the committed templates.

## License

MIT
