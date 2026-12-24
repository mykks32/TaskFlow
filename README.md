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
  common         — Result/AppError types + the HTTP response envelope
  config         — env loading (load / env / env_or)
  contracts      — gRPC defs (generated from proto/) + event payloads
  observability  — tracing/logging init
  messaging      — RabbitMQ connection helpers
tools/       # helper binaries shipped in the images
  healthcheck    — container healthcheck probe (the distroless image has no curl)
infrastructure/  # Prometheus (+ alert rules), Grafana, RabbitMQ, Postgres init config
  terraform/     #   AWS: bootstrap/ (one-time) + app/ (per-environment stack)
docker/          # Dockerfile (multi-stage) + compose.yaml (apps), compose.deps.yaml, compose.monitoring.yaml
env/             # real env files (gitignored): shared.env + one per service
env.example/     # committed env templates
.github/         # CI, CD (dev → stg → prod), rollback, dependabot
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
> `make down && docker volume rm taskflow_postgres-data && make up`.

## Docker

One multi-stage `docker/Dockerfile` builds any service, selected by the `APP` build arg.
It has no defaults: the builder/runtime images, apt packages, `PROFILE`, `BINS` and
`RUN_USER` all come from the `# Build` section of `env/shared.env`, which compose and
the Makefile pass in:

```bash
make image APP=user-service
```

Compose is split into three files under `docker/`:

| File | Services |
|---|---|
| `compose.deps.yaml` | Postgres, Redis, RabbitMQ |
| `compose.monitoring.yaml` | Prometheus, Loki, Alloy, Grafana |
| `compose.yaml` | the five app services (needs `compose.deps.yaml`) |

Run them anchored at the repo root (the Makefile does this for you). `make up` is infra only:

```bash
docker compose --project-directory . --env-file env/shared.env \
  -f docker/compose.deps.yaml -f docker/compose.monitoring.yaml up -d
```

### Running the services in Docker

The app services live in `docker/compose.yaml`, so `make up` stays infra-only.
To build and run **everything** (infra + all five services) in Docker:

```bash
make stack
# equivalent to:
docker compose --project-directory . --env-file env/shared.env \
  -f docker/compose.deps.yaml -f docker/compose.monitoring.yaml -f docker/compose.yaml \
  up -d --build
```

Each service is built from `docker/Dockerfile` (via `APP` build-arg) and reaches
infra by container hostname (`postgres`, `redis`, `rabbitmq`). `make down` stops
everything. Published ports: api-gateway `8080`, realtime `8082`, user/task gRPC
`50051`/`50052`.

## CI / CD

| Workflow | Trigger | What it does |
|---|---|---|
| `ci.yml` | pull request (and as stage 1 of `cd.yml`) | fmt · clippy · unit tests, integration tests against Postgres/Redis/RabbitMQ, `cargo audit`, Terraform fmt/validate, Trivy vulnerability + secret scan |
| `cd.yml` | push to `main` | CI → build all five images **once** and push to ECR (tag = 7-char sha) → Trivy image scan → deploy **dev → stg → prod** with the same images |
| `rollback.yml` | manual | Redeploy an older tag to one environment (images only; migrations are forward-only and not reverted) |
| `deploy.yml` | called by the above | `terraform apply` for one environment, then smoke-tests `GET /health` |

Each deploy binds to a GitHub Environment (`dev`, `stg`, `prod`) — put
**required reviewers on `prod`**, otherwise prod deploys automatically.
Dependabot keeps Cargo, Actions, Docker Compose images and Terraform current. The Dockerfile base images (`BUILDER_IMAGE`, `RUNTIME_IMAGE` in `env.example/shared.env`) are bumped by hand.

## Deploying to AWS

| | Local | AWS (dev, stg, prod) |
|---|---|---|
| Services | Docker Compose | ECS Fargate behind an ALB (+ WAF) |
| Postgres | one container, two databases | one RDS instance per service (`taskflow_users`, `taskflow_tasks`) |
| Redis | container | ElastiCache Valkey (TLS, `rediss://`) |
| RabbitMQ | container | Amazon MQ for RabbitMQ (TLS, `amqps://`) |
| Secrets | `env/*.env` | Secrets Manager, injected per service |
| Metrics · alerts | Prometheus · Grafana | Managed Prometheus (same `alerts.yml`) → SNS email; Managed Grafana optional |
| Logs | Loki | CloudWatch Logs |

Traffic: the ALB sends `/ws` to `realtime-service` and everything else to
`api-gateway`. Services find each other through ECS Service Connect
(`http://user-service:50051`, …). Each service runs its own migrations on start.
Sizes per environment live in `infrastructure/terraform/app/env/<env>.tfvars`.

**One-time setup**

1. With admin credentials: `make bootstrap GITHUB_REPO=owner/repo AWS_REGION=ap-south-1`
   (S3 state bucket, ECR repos, GitHub OIDC roles). Keep its local state file safe.
2. GitHub repository variables: `AWS_REGION`, `AWS_BUILD_ROLE_ARN`, `TF_STATE_BUCKET`
   (from the bootstrap outputs).
3. GitHub environments `dev`, `stg`, `prod`, each with variables
   `AWS_DEPLOY_ROLE_ARN`, `ALARM_EMAIL` and `CERTIFICATE_ARN` (ACM, same region;
   **required for prod**). Add required reviewers on `prod`.
4. After the very first deploy of an environment, run `make ecs-restart ENV=<env>`
   so every service sees the others through Service Connect (repeat when you add a service).
5. Point your domain at the load balancer (`terraform output url`) and confirm the alert email.

**By hand**: `make ecr-login push`, then `make plan|deploy ENV=stg TAG=<sha>`
(needs `TF_STATE_BUCKET`). `make tf-check` validates without AWS access.

**Not included yet**: DNS/certificate creation, distributed tracing, separate AWS
accounts per environment, least-privilege deploy roles (bootstrap grants
`PowerUserAccess`), Terraform plan on PRs. Every environment costs money while it
exists — including an idle dev (NAT gateway, RDS ×2, ElastiCache, Amazon MQ).

## Conventions

- **Commits:** Conventional Commits (`feat(scope):`, `fix:`, `chore:`, `docs:`),
  grouped by concern, no attribution trailers. See `.claude/skills/git-commit`.
- **Dependencies:** declared once in the root `[workspace.dependencies]` and
  referenced from member crates with `<dep>.workspace = true`.
- **Config/secrets:** env only. `env/` holds the real files (`shared.env` + one per
  service) and is gitignored; `env.example/` holds the committed templates.

## License

MIT
