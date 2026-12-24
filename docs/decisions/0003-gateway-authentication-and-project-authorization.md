# 0003: Gateway authentication and project authorization

Status: accepted · 2026-12-25

## Context

The REST API had no authentication. Callers sent their own identity in the
body (`owner_id`, `created_by`, `updated_by`, `assigned_by`), and task-service
did no access checks. Anyone could create, list, update or assign tasks in any
project. Because realtime rooms admit project members (see 0001), a caller
could also assign themselves a task in a foreign project and then join its
room. `PATCH /tasks/:id` and `POST /tasks/:id/assign` carry no project id, and
task-service's gRPC port is reachable inside the VPC, so the gateway alone
can't enforce project rules.

## Decision

- **Authentication is in the gateway.** Every REST route except `/health`,
  `/metrics` and `/auth/{register,login,verify}` needs
  `Authorization: Bearer <jwt>`.
  - The `AuthUser` extractor reads the header only, never the query or a
    cookie.
  - It calls user-service `VerifyToken` with a 5 s timeout, and rejects
    `valid=false` or `expires_at <= now`.
  - `JWT_SECRET` stays only in user-service. The gateway never decodes the JWT.
  - `AuthUser` is the first extractor, so a bad token gets 401 before any 400
    or 422.
  - The token is wrapped in a type with a redacting `Debug`, and is never
    logged.
- **Identity comes from the token.** The gateway removed the identity fields
  from request bodies. If old clients still send them, the gateway ignores
  them. It fills `owner_id`, `created_by`, `updated_by`, `assigned_by` and the
  new `ListTasksRequest.caller_id` from the token.
- **Authorization is in task-service,** from the caller id in each gRPC
  request.
  - **Create project:** any caller, who becomes the owner.
  - **Create, list and update task:** any project member, meaning the owner or
    anyone ever assigned a task in the project (`has_access`, the same check
    realtime uses).
  - **Assign:** the project owner only. This closes the self-assign path into a
    foreign project and its room.
  - Every check runs before the write and before publishing any event.
  - **Unknown project:** `PERMISSION_DENIED`, so project existence doesn't
    leak.
  - **Unknown task:** `NOT_FOUND`.
  - **Empty or invalid caller:** `INVALID_ARGUMENT`.
- **`GET /users/:id`:** any signed-in user can read any user. The response
  includes the user's email.
- **HTTP status codes,** all in the `{data, error, requestId}` envelope:

  | Status | Meaning |
  |---|---|
  | 401 `UNAUTHENTICATED` | Missing, malformed, invalid or expired token. Sent with `WWW-Authenticate: Bearer`. |
  | 403 `PERMISSION_DENIED` | The caller has no access. |
  | 503 `UNAVAILABLE` | user-service is unreachable, or `VerifyToken` is unavailable, times out or exceeds its deadline. |
  | 500 `INTERNAL` | Any other `VerifyToken` error, so clients aren't told to log in again for our fault. |

## Consequences

- **Breaking change for REST clients.** Every call except auth and health
  needs a token:
  - Create Task on an unknown project returns 403 instead of 400.
  - List Tasks on an unknown project returns 403 instead of an empty page.
- **Rollout:** deploy task-service before, or together with, the gateway in
  each environment.
- **Load:** each authenticated request costs one gRPC call to user-service. If
  user-service is down, the protected routes return 503. A missing or
  malformed header is rejected without that call.
- **Unit-test coverage:** the per-action rules are covered by task-service
  integration tests (`tests/grpc_behaviour.rs`). `TasksService` needs a live
  broker channel to construct, so `make test` only covers the pure helpers.
- **Known limits and follow-ups:**
  - **Internal gRPC callers are trusted** to state the caller id. All ECS
    services share one security group that allows all ports between them
    (`infrastructure/terraform/app/network.tf`). Code execution in any app
    container could therefore act as any user against task-service.
    - Follow-up: a separate security group per service, letting only the
      gateway, realtime and worker reach task-service's gRPC port.
    - Later: a signed identity or mTLS between services.
  - **Membership means "ever assigned" and can't be revoked,** and a member can
    edit any task in the project. Reassigning adds a row and never removes the
    old one (see
    `known_bug_assign_task_keeps_single_assignment_when_task_is_reassigned`).
    Follow-up: base membership on current assignments, and add an owner-only
    way to remove a member.
  - **An outsider can tell whether a known task id exists:** they get 404 for
    an unknown task and 403 for a foreign one. Task ids are random UUIDs, so
    this only matters for a leaked id.
  - **`assignee_id` is not checked against user-service,** so the owner can
    assign ids that don't belong to any user.
  - **Garbage tokens still cost a `VerifyToken` call,** because there is no
    token length or shape check before it. The gateway has no concurrency
    limit. Follow-up: reject tokens over about 4 KB or not shaped like a JWT,
    and add a load-shed layer.
  - **Any signed-in user can read any user's email by id.** Ids are visible to
    co-members, and the only rate limit is the WAF's per-IP limit.
  - **JWTs have no `iss`/`aud` claims and no revocation.** A stolen token stays
    valid until it expires.
