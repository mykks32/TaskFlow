# Bruno API tests

HTTP request collection for TaskFlow's public API (the **api-gateway**), tested
with [Bruno](https://usebruno.com).

## Layout

```
Auth/     POST /auth/register · /auth/login · /auth/verify
Users/    GET  /users/:id
Errors/   failure / edge cases (409, 400, 401, 404, …)
environments/  local (localhost:8080) · docker (Kiri hostname)
```

## Setup

1. Bruno → **Open Collection** → select this `bruno/` folder.
2. Pick an environment (top-right): **local** or **docker**.

## Run the API

```bash
make up                        # Postgres/Redis/RabbitMQ
make migrate APP=user-service
make run APP=user-service      # gRPC backend on :50051
make run APP=api-gateway       # REST gateway on :8080
```

Then run the requests top-to-bottom: **Register → Login → Verify Token → Get
User**. Register/Login save `token` and `userId` into the environment via a
post-response script, so later requests reuse them automatically.

## Endpoints

| Method | Path | Body | Success |
|--------|------|------|---------|
| POST | `/auth/register` | `{ email, name, password }` | `{ token, user }` |
| POST | `/auth/login` | `{ email, password }` | `{ token, user }` |
| POST | `/auth/verify` | `{ token }` | `{ valid, user_id }` |
| GET | `/users/:id` | — | `{ id, email, name }` |

## Saved examples (Postman-style)

Each main request (Auth/Users) carries **saved request/response examples** — open
a request and use the **Examples** dropdown (top-right) to see them:

| Request | Examples |
|---------|----------|
| Register | Success (200) · Duplicate Email (409) |
| Login | Success (200) · Wrong Password (401) |
| Verify Token | Valid (200) · Invalid (200, `valid:false`) |
| Get User | Found (200) · Not Found (404) |

## Error cases (`Errors/`)

| Request | Expected |
|---------|----------|
| Register - Duplicate Email | 409 Conflict |
| Register - Missing Password | 400 Bad Request |
| Login - Wrong Password | 401 Unauthorized |
| Verify Token - Invalid | 200 `{ valid: false }` |
| Get User - Not Found | 404 Not Found |
| Get User - Invalid Id | 400 Bad Request |
