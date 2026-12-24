# 0002: Notification jobs on RabbitMQ with live status

Status: accepted · 2026-12-24

## Context

notification-worker handled task events inline: it logged a line, retried
in process and dropped the event on failure. No client could see whether a
notification went out. Users want notification delivery as background jobs with
retries, and a live `queued → running → succeeded | failed` status in the
project room (see 0001 for rooms and their access checks). The worker has no
database. A per-service RDS would add cost and a migration pipeline per
environment for a status query nobody needs yet.

## Decision

- Each `task.assigned` creates one notification job for the assignee.
  `task.created` and `task.updated` create none. The job id is UUID v5 of
  (routing key, task_id, recipient, `at`), so a redelivered event maps to the
  same job.
- Jobs are messages on the durable queue `notifications.jobs`. A failed
  attempt is re-published to a delay-tier queue `notifications.jobs.delay.<ms>`
  (per-queue TTL, dead-lettered back to the work queue) with delays of
  base × 1/5/15 (`NOTIFICATION_RETRY_BASE_MS`, default 1000 ms).
  `NOTIFICATION_RETRY_MAX` (default 5) retries, then `failed`.
- Job state lives in Redis `notification:job:<id>` (24h TTL), not in a
  database. Lua scripts make each transition atomic:
  - an atomic claim with a 30s lease plus an `enqueued` flag (dedupe that
    can't lose a job);
  - an attempt-aware `begin_run`, which skips stale or terminal attempts;
  - conditional re-announce and conditional reset paths.
- Every transition is announced before the job message is published, as a
  confirmed `NotificationJobEvent` under `notification.<status>` on
  `taskflow.events`. So `queued` always precedes `running` on the wire. A
  retry appears as a new `queued` carrying `attempt` and a public `error` code
  (`provider_unavailable`, `forced_failure` or `retries_exhausted`), never
  internal text.
- The worker's planner queue binds only `task.#`, so it never consumes its
  own `notification.*` events.
- realtime-service binds its existing shared queue to `notification.#` as well,
  and pushes `{"type":"notification_event",...}` to `project:<id>` with the
  same access checks as before.
- Delivery sits behind a `Notifier` trait, which only logs today.
  `NOTIFICATION_FAIL_FIRST=N` fails the first N attempts of every job, for
  demos and tests. It defaults to off and is never set in Terraform.
- Failure handling:
  - permanent errors (bad payload) are acked and dropped;
  - transient Redis or broker errors back off and are requeued;
  - a closed channel or connection makes the process exit, so ECS restarts it;
  - SIGTERM drains the in-flight delivery before exit.

## Consequences

- There is no HTTP job-status query. A later endpoint can read the Redis key
  through a worker API, or the worker can get its own database.
- Delivery is at least once. A crash between `send` and recording success
  can send twice, and a redelivered message for the same attempt can run
  again.
- Status frames may arrive out of order across realtime replicas. Clients
  order them by `data.at` and `attempt`.
- The worker now needs `REDIS_URL` on AWS (Secrets Manager `service_secrets`).
  Apply that before the new worker image runs. The ElastiCache security group
  already admits the app security group. Contracts are additive, so the
  services can be deployed in any order.
- The worker queues have no length limit. A long worker outage under heavy
  assignment traffic grows them unbounded. Adding `x-max-length` later means
  deleting the durable queues first (`PRECONDITION_FAILED`).
- realtime trusts any `notification.*` message on the broker, as it does
  `task.*`. Anyone with broker publish rights can forge frames into a room.
- Integration tests: the worker tests use a per-test exchange and are
  isolated. The realtime notification tests use the real exchange, so they
  need the stack rebuilt and the `notification-worker` container stopped
  while they run. `make test-integration` does not do this yet.
