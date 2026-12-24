# Security (always applies)

- TaskFlow is a public repository. Never commit secrets, real hostnames,
  account IDs or tokens.
- `env/` holds real values and is gitignored: use `env.example/` to learn
  variable names; never print, log or copy values out of `env/`, and edit it
  only when the user asks.
- Secrets reach AWS through Secrets Manager (`service_secrets` in Terraform),
  never through GitHub variables, build args or committed files.
- Every endpoint that reads or changes a project/task must check the caller's
  access to that project.
