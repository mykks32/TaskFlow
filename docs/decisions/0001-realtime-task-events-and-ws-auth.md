# 0001: Realtime task events and authenticated WebSocket rooms

Status: accepted · 2026-12-24

## Context

Task events (`TaskCreated`, `TaskUpdated`, `TaskAssigned`) reached only
notification-worker. realtime-service served open, unauthenticated free-form
rooms (`/ws?room=<name>`), so nothing pushed task changes to clients, and any
client could join any room. `.claude/rules/security.md` requires a project
access check on every read of project data. realtime-service runs as several
ECS tasks behind the ALB `/ws` route, and task-service owns project data
(database per service).

## Decision

- realtime-service consumes `task.#` from the `taskflow.events` topic exchange
  through one shared durable queue, `realtime.task-events` (60s message TTL,
  prefetch 32, 3 retries, then dropped). It re-publishes each event to Redis
  `room:project:<id>`, so every replica delivers it to its local sockets. A
  per-replica queue would send N copies through Redis.
- `TaskUpdated` and `TaskAssigned` gain an optional `project_id`. Events
  without one, from older publishers, are skipped.
- Clients connect with `GET /ws?project_id=<uuid>`. Before the upgrade,
  realtime-service reads the JWT from `Authorization: Bearer` or
  `Sec-WebSocket-Protocol: bearer, <jwt>`, never from the query string. It
  verifies the token with user-service `VerifyToken` and checks access with the
  new task-service `CheckProjectAccess`. A failed connect gets a plain HTTP error:
  400 for a bad `project_id`, 401 for a bad or expired token, 403 when the user
  has no access to the project, 503 when an upstream service fails. The socket
  closes with code 4001 when the token expires.
- Access rule, held in task-service only: the project owner, or the assignee
  of any task in the project. No membership table.
- Free-form rooms are removed. Project rooms are push-only: client frames are
  ignored and capped at 4 KiB.
- The JWT secret stays in user-service only. realtime-service gets just
  `REDIS_URL` and `RABBITMQ_URL` from Secrets Manager.

## Consequences

- realtime-service now depends on RabbitMQ, user-service and task-service.
  While either service is down, new connections get 503 and existing sockets
  stay open.
- Delivery is at most once and live only, with no replay. Clients refetch
  state through the gateway. task-service publishes without confirms.
- Access is checked once, at connect. A user who loses access keeps
  receiving thin events until their token expires (at most `JWT_EXPIRY_SECS`).
- Queue arguments are fixed once the queue is created. Changing the TTL means
  deleting `realtime.task-events` first, or the broker refuses with
  `PRECONDITION_FAILED`.
- Rollout: roll out task-service and user-service before realtime-service in
  each environment, or accept a short window where every `/ws` connect gets
  503 (`CheckProjectAccess` is unimplemented on old task-service). Apply the
  Terraform `service_secrets` change before the new realtime image, which will
  not start without `RABBITMQ_URL`.
- Clients of `?room=` break.
- Known gap, not addressed here: api-gateway authenticates no route. Anyone
  can assign themselves to a task and pass `CheckProjectAccess`, so project
  isolation holds only once the gateway verifies the caller and checks project
  access, reusing `CheckProjectAccess`.
