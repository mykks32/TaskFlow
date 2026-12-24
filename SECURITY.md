# Security policy

## Reporting a vulnerability

Please don't open a public issue for a security problem. Report it privately
through GitHub: **Security → Report a vulnerability** on this repository.

Include what you found, how to reproduce it, and what an attacker could do
with it. You should get a first reply within a few days.

## Scope

TaskFlow is a learning and reference project, not a hosted service. In scope:

- authentication and authorization in the services (`apps/`);
- secrets handling and infrastructure code (`infrastructure/`, `docker/`);
- the CI/CD workflows (`.github/workflows/`).

Known, accepted limits are recorded in `docs/decisions/` (for example
0003, gateway authentication and project authorization).

## Secrets in this repository

No real secrets are committed. Real values live in `env/`, which is
gitignored; `env.example/` holds placeholders only. Test code uses fake
credentials on purpose (dummy passwords, unsigned JWTs) to exercise failure
paths, and Bruno examples show tokens as `<jwt>`.
