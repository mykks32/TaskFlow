# syntax=docker/dockerfile:1
# check=skip=InvalidDefaultArgInFrom
# One image per service. No defaults: build args come from `# Build` in env/shared.env.
ARG BUILDER_IMAGE
ARG RUNTIME_IMAGE

# Stage 1: compile every workspace binary
FROM ${BUILDER_IMAGE} AS builder
ARG APT_PACKAGES
ARG PROFILE
ARG BINS
ARG RUN_USER
WORKDIR /build

# Fail fast on missing or unsafe values, then install build tools (protoc).
RUN set -eu; \
    : "${APT_PACKAGES:?APT_PACKAGES is required}"; \
    : "${BINS:?BINS is required}"; \
    : "${RUN_USER:?RUN_USER is required}"; \
    case "$RUN_USER" in \
      root|0|root:*|0:*) echo "RUN_USER must be a non-root user" >&2; exit 1 ;; \
    esac; \
    case "${PROFILE:-}" in \
      release|debug) ;; \
      *) echo "PROFILE must be release or debug" >&2; exit 1 ;; \
    esac; \
    apt-get update \
    && apt-get install -y --no-install-recommends ${APT_PACKAGES} \
    && rm -rf /var/lib/apt/lists/*

COPY . .

# Cache mounts speed up rebuilds; ./vendor (from `make vendor`) enables an
# offline build. Binaries are copied out because target/ is a cache mount.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/build/target,sharing=locked \
    set -eu; \
    if [ "$PROFILE" = release ]; then FLAG=--release; else FLAG=; fi; \
    if [ -d vendor ]; then \
      mkdir -p .cargo; \
      printf '[source.crates-io]\nreplace-with = "vendored-sources"\n\n[source.vendored-sources]\ndirectory = "vendor"\n' > .cargo/config.toml; \
      OFFLINE=--offline; \
    else OFFLINE=; fi; \
    cargo build --locked $OFFLINE $FLAG --workspace; \
    mkdir -p /build/bin; \
    for bin in $BINS; do cp "target/$PROFILE/$bin" /build/bin/; done; \
    cp "target/$PROFILE/healthcheck" /build/healthcheck

# Stage 2: pick one binary; fails if APP is empty or not in BINS
FROM builder AS select
ARG APP
RUN test -n "$APP" && test -f "/build/bin/$APP" && cp "/build/bin/$APP" /build/app

# Stage 3: minimal non-root runtime (distroless: no shell, no package manager)
FROM ${RUNTIME_IMAGE} AS runtime
ARG RUN_USER
COPY --from=select /build/app /usr/local/bin/app
# Probe for the Docker Compose healthchecks (tools/healthcheck); the image has no shell or curl.
# On AWS, ECS relies on the load balancer's health check instead.
COPY --from=builder /build/healthcheck /usr/local/bin/healthcheck
USER ${RUN_USER}
ENTRYPOINT ["/usr/local/bin/app"]
