# Bruno API collection

Requests, saved examples and assertions for TaskFlow's public HTTP API (the
**api-gateway**), for [Bruno](https://usebruno.com). Every route in
`apps/api-gateway/src/modules/mod.rs` has one request here.

## Layout

```
Auth/          Register · Login · Verify Token
Users/         Get User
Projects/      Create Project
Realtime/      Health · Connect (WebSocket, manual; realtime-service, not the gateway)
Tasks/         Create Task · List Tasks · List Tasks - Next Page · Update Task · Assign Task
environments/  local (http://localhost:8080, localhost:8082) · docker (Kiri proxy hostname)
```

## Run the API

```bash
make stack    # infra + all 5 services in Docker; gateway on 127.0.0.1:8080
curl -s 127.0.0.1:8080/health   # prints "ok" when the gateway is up
```

`make up` starts only the infrastructure (Postgres, Redis, RabbitMQ), which is
not enough: the Projects and Tasks requests need task-service and the Auth and
Users requests need user-service, both behind the gateway.

## Environments

- **local**: `http://localhost:8080`. Use this one. It works with `make stack`
  and with services run by hand (`make run APP=...`).
- **docker**: `http://api-gateway.taskflow.kiri.localhost`. Only for when you run
  the Kiri local proxy yourself; nothing in this repo configures that hostname.
  Otherwise use `local`.

Both declare `token`, `userId`, `projectId`, `taskId`, `afterCursor` and `email`
empty. Keep them empty in git. They also declare `realtimeUrl` (host and port of
the realtime-service, no scheme: `localhost:8082` locally,
`realtime-service.taskflow.kiri.localhost` in docker).

## Run the collection

From the CLI (same pinned version as CI):

```bash
make test-api
# or
cd bruno && npx --yes @usebruno/cli@4.4.0 run --env local
```

In the app: **Open Collection** → this `bruno/` folder → pick the **local**
environment → run the collection, or run requests top to bottom.

## Authentication

Only `/health`, `/metrics`, `/auth/register`, `/auth/login` and `/auth/verify`
are public. Every other REST request (Get User, Create Project, Create Task,
List Tasks, List Tasks - Next Page, Update Task, Assign Task) sends
`Authorization: Bearer {{token}}`, so run **Register** or **Login** first: they
set `token` and `userId`. The caller's identity comes from the token. The old
body fields `owner_id`, `created_by`, `updated_by` and `assigned_by` are gone
(ignored if still sent); `assignee_id` stays in the Assign Task body.

- **401 `UNAUTHENTICATED`** (with `WWW-Authenticate: Bearer`): the token is
  missing, malformed, invalid or expired. Checked before the body, so a bad
  token gives 401 even when the body would give 422. Fix: log in again.
- **403 `PERMISSION_DENIED`**: the token is fine but you may not do this.
  Rules: anyone can create a project; creating, listing or updating tasks needs
  membership (project owner, or assigned to a task in it); assigning needs the
  project owner; `GET /users/:id` is open to any signed-in user. An unknown
  project is 403 too (existence does not leak); an unknown task is 404.
- **503 `UNAVAILABLE`**: user-service (token check) or task-service is down.

Manual walkthrough order for one user: **Register → Create Project → Connect →
Create Task → Assign Task**. It works because you own the project; Assign Task
assigns `{{userId}}`, yourself, which is allowed for the owner. Trying a 403
needs a second user (Register again with another email, keep the first project
id, and call Create Task or Assign Task with the new token).

Requests share values through runtime variables set in their scripts, so run
them in order: **Register → Login → Verify Token → Create Project → Create Task
→ List Tasks → List Tasks - Next Page → Update Task → Assign Task → Get User**
(Realtime requests are independent of that chain).

- Register picks a fresh `email` (`alice+<timestamp>@example.com`) so the
  collection can be re-run without a 409; Login reuses it.
- Register/Login set `token` and `userId`; Create Project sets `projectId`;
  Create Task sets `taskId`; List Tasks sets `afterCursor`.
- These are runtime variables (`bru.setVar`), not environment variables, so
  `bru run` does not write them back into `environments/*.bru`.

Every request has an `assert {}` block (status code, `error` null on success,
`requestId` present, key data fields) and a `tests {}` block (e.g. `requestId`
matches the `x-request-id` header). A run fails if the API drifts.

## Realtime (WebSocket)

The realtime-service is separate from the gateway (default port 8082, no
`{ data, error, requestId }` envelope). It requires a JWT.

- `Realtime/Health`: `GET /health` returns plain `ok`. Runs and asserts in `bru run`.
- `Realtime/Connect`: WebSocket `ws://{{realtimeUrl}}/ws?project_id={{projectId}}`
  with `Authorization: Bearer {{token}}`. The room is `project:<id>`; the old
  `room` parameter is gone. Its Docs tab describes auth, the 400/401/403/503
  pre-upgrade errors, the 4001 close and the frame shapes.

**`bru run` cannot test WebSockets.** CLI 4.4.0 parses `type: ws` requests but
fails them with "Unsupported protocol ws:", and it cannot assert on received
messages. Connect is therefore tagged `manual`, and `make test-api` and CI run the
CLI with `--exclude-tags=manual`, so it is left out of automated runs. Test it by hand:

- Bruno desktop: run Auth/Register (or Login) and Projects/Create Project so
  `token` and `projectId` are set, connect `Realtime/Connect`, then run
  Tasks/Create Task, Update Task and Assign Task one at a time (not the runner)
  to see `task_event` frames. Assign Task also streams `notification_event`
  frames. The socket is push-only; frames you send are ignored.
- Or `wscat -c "ws://localhost:8082/ws?project_id=<uuid>" -H "Authorization: Bearer <jwt>"`.
- Browsers: `new WebSocket(url, ["bearer", token])`.

Frames from the server are JSON text:
`{"type":"presence","event":"join"|"leave","room","client","clients"}` and
`{"type":"task_event","room":"project:<id>","event":"task.created|task.updated|task.assigned","data":{...}}` and
`{"type":"notification_event","room":"project:<id>","event":"notification.queued|running|succeeded|failed","data":{"job_id","task_id","project_id","recipient_id","kind":"task_assigned","status","attempt","max_attempts","error","at"}}`.

Notification jobs: only Assign Task creates one. Normal sequence is
`task.assigned`, then `notification.queued`, `running`, `succeeded` (attempt 1).
A failed attempt with retries left sends a new `queued` with `attempt` 2 and an
`error` code (delays 1s, 5s, 15s; 6 attempts total with the default
`NOTIFICATION_RETRY_MAX=5`); after the last attempt the frame is
`notification.failed`. Order frames by `data.at` and `attempt`, since they can
arrive out of order with several realtime replicas. For a demo, set
`NOTIFICATION_FAIL_FIRST=N` in `env/notification-worker.env` and restart the
worker: N=1 shows one retry then success, N=99 shows retries then failed. Demo
and test only; never set it in a deployed environment. Frame examples in the
request's Docs tab are illustrative, not copied from a run.

## Endpoints

| Method | Path | Body | Success `data` |
|--------|------|------|----------------|
| POST | `/auth/register` | `{ email, name, password }` | `{ token, user { id, email, name } }` |
| POST | `/auth/login` | `{ email, password }` | `{ token, user }` |
| POST | `/auth/verify` | `{ token }` | `{ valid, user_id }` (invalid token: 200, `valid: false`) |
| GET | `/users/:id` (Bearer) | — | `{ id, email, name }` |
| POST | `/projects` (Bearer) | `{ name }` | `{ id, name, owner_id }` |
| POST | `/projects/:project_id/tasks` (Bearer, member) | `{ title, description? }` | task |
| GET | `/projects/:project_id/tasks?first=&after=` (Bearer, member) | — | `[task]` + `meta`, `links` |
| PATCH | `/tasks/:id` (Bearer, member) | `{ title, description?, status }` | task |
| POST | `/tasks/:id/assign` (Bearer, project owner) | `{ assignee_id }` | task |
| GET | `{{realtimeUrl}}/health` (realtime-service) | — | plain text `ok` |
| WS | `{{realtimeUrl}}/ws?project_id=<uuid>` (realtime-service, Bearer token) | none (push-only) | presence, task_event and notification_event JSON frames (manual, see Realtime) |

A task is `{ id, project_id, title, description, status, assignee_id }`;
`status` is `todo`, `in_progress` or `done`.

Envelope: single-resource routes return `{ data, error, requestId }`, with
`error { status, message }` and `data: null` on failure. The list route returns
`{ data, meta, links, requestId }` (no `error` key). Errors from the gRPC
backends map to 400 `INVALID_ARGUMENT`, 401 `UNAUTHENTICATED`, 403
`PERMISSION_DENIED`, 404 `NOT_FOUND`,
409 `ALREADY_EXISTS`, 503 `UNAVAILABLE`. A missing or mistyped JSON field gives
422 and a missing `content-type: application/json` gives 415; both are plain
text, not the envelope.

`PATCH /tasks/:id` is a full update: an omitted `description` is stored as ""
and overwrites the existing one.

## Saved examples

Open a request and use the **Examples** dropdown. Bodies come from runs against
`make stack`; ids are from a local database and tokens are truncated. The 401
and 403 examples (and the Missing Name, Missing Title and Missing Assignee 422s)
were written from the gateway code after the authentication change, and are
illustrative until re-captured from a run.

| Request | Examples |
|---------|----------|
| Register | Success 200 · Duplicate Email 409 · Empty Fields 400 · Missing Password 422 |
| Login | Success 200 · Wrong Password 401 · Missing Password 422 |
| Verify Token | Valid 200 · Invalid 200 (`valid: false`) · Missing Token 422 |
| Get User | Found 200 · Invalid Id 400 · Not Found 404 · No Token 401 |
| Create Project | Success 200 · Empty Name 400 · Missing Name 422 · No Token 401 |
| Create Task | Success 200 · Invalid Project Id 400 · Unknown Project 403 · Empty Title 400 · Missing Title 422 · Not a Member 403 · No Token 401 |
| List Tasks | Page 1 200 · Unknown Project 403 · Invalid Project Id 400 · Invalid First 400 · Not a Member 403 · No Token 401 |
| List Tasks - Next Page | Last Page 200 · Invalid Cursor 400 · Not a Member 403 · No Token 401 |
| Update Task | Success 200 · Invalid Status 400 · Invalid Task Id 400 · Not Found 404 · Missing Status 422 · Not a Member 403 · No Token 401 |
| Assign Task | Success 200 · Invalid Task Id 400 · Invalid Assignee 400 · Not Found 404 · Missing Assignee 422 · Not Owner 403 · No Token 401 |

## Known API bugs

The examples show what the API returns today, bugs included. Details are in
each request's **Docs** tab.

- Realtime presence is never refreshed after
  `PRESENCE_TTL_SECS`, and a slow client silently misses messages (more than 128 behind).
- `assignee_id` is not checked against user-service, and project membership
  means "ever assigned" with no revocation.
- `assignee_id` comes back "" from Update Task and List Tasks after the task
  was assigned; only the Assign Task response shows it.
- Reassigning a task to a different user keeps the old assignment row.
- `links.next` does not URL-encode the cursor. Cursors are URL-safe base64
  today, so the links work, but nothing guarantees it.
