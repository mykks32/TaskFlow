## What and why

<!-- What changes, and the problem it solves. Link the issue or ADR if there is one. -->

## How it was tested

- [ ] `make fmt-check lint test`
- [ ] `make test-integration` (if services, contracts or migrations changed)
- [ ] Bruno requests run against `make stack` (if gateway routes changed)

## Checklist

- [ ] Conventional Commit messages
- [ ] No secrets, real hostnames, account ids or tokens (use `env.example/` and `<jwt>` placeholders)
- [ ] New env var or port also added to `env.example/` and `infrastructure/terraform/app/main.tf`
- [ ] Endpoints that read or change a project or task check the caller's access
- [ ] `bruno/` updated if a gateway route, body or error mapping changed
- [ ] ADR in `docs/decisions/` for a design decision
