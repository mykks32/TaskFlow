---
paths:
  - "apps/*/migrations/**"
  - "infrastructure/postgres/**"
---

# SQL migrations

- Forward-only: never edit a migration that may have been applied; add
  `NNNN_<name>.sql` with the next number.
- Database per service: `taskflow_users` (user-service), `taskflow_tasks`
  (task-service). No cross-database references.
- `UUID PRIMARY KEY DEFAULT gen_random_uuid()`, `TIMESTAMPTZ NOT NULL DEFAULT now()`.
- Foreign keys need an explicit `ON DELETE` and an index on the FK column.
- Adding `NOT NULL` to an existing table needs a default or a backfill in the
  same migration. Large tables: create indexes `CONCURRENTLY` in their own file.
- Apply locally with `make migrate APP=<service>`.
