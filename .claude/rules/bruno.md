---
paths:
  - "bruno/**"
  - "apps/api-gateway/src/modules/**"
  - "apps/api-gateway/src/common/error.rs"
---

# Bruno collection (`bruno/`)

- `bruno/` documents the api-gateway's public REST API and is run with `bru run`.
  It must match the routes in `apps/api-gateway/src/modules/mod.rs`.
- A change to a gateway route, request/response body or error mapping is not done
  until the collection is updated: delegate to the `api-collection` agent.
- One `.bru` per route; examples for success and every error status; `assert`
  blocks on status and the `{ data, error, requestId }` envelope.
- Environments keep variables empty in git; never commit real tokens or hostnames.
