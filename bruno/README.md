# Bruno API tests

gRPC request collection for TaskFlow, tested with [Bruno](https://usebruno.com).

## Setup

1. Open Bruno → **Open Collection** → select this `bruno/` folder.
2. Import the proto so Bruno knows the service: **Collection settings → gRPC →
   add proto file** → `crates/contracts/proto/user.proto`.
3. Select the **local** environment (top-right). It sets `grpcUrl=localhost:50051`.

## Run the service

Bruno connects to the gRPC server directly, so run it on the host (not via the
Kiri-proxied Docker port):

```bash
make up                       # Postgres/Redis/RabbitMQ
make migrate APP=user-service
make run APP=user-service     # binds localhost:50051
```

## Requests (run top to bottom)

| # | Request | Notes |
|---|---------|-------|
| 1 | Register | Creates a user; saves `token` + `userId` to the environment |
| 2 | Login | Logs the same user in; refreshes `token` |
| 3 | Verify Token | Uses the saved `{{token}}` |
| 4 | Get User | Uses the saved `{{userId}}` |

Register/Login capture the JWT and user id into environment vars via a
post-response script, so Verify Token / Get User work without copy-paste.

## Examples (error / edge cases)

`user-service/examples/` holds variations that exercise each failure mode:

| Request | Expected gRPC status |
|---------|----------------------|
| Register - Duplicate Email | `ALREADY_EXISTS` |
| Register - Missing Password | `INVALID_ARGUMENT` |
| Login - Wrong Password | `UNAUTHENTICATED` |
| Verify Token - Invalid | OK, body `{ valid: false }` |
| Get User - Not Found | `NOT_FOUND` |
| Get User - Invalid Id | `INVALID_ARGUMENT` |

