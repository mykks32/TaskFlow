# syntax=docker/dockerfile:1
# Shared multi-stage build. The builder compiles the ENTIRE workspace once; the
# `APP` arg only selects which binary the final stage ships — so when Compose
# builds all five images, the expensive compile layer is built once and reused.
#   docker build -f docker/Dockerfile --build-arg APP=user-service -t taskflow/user-service .

ARG RUST_VERSION=1
# PROFILE: "release" (default, used by CI/GHCR) or "debug" (lower memory + faster,
# handy for local builds on a memory-constrained Docker VM). Pass via build-arg.
ARG PROFILE=release

FROM rust:${RUST_VERSION}-slim-bookworm AS builder
ARG PROFILE
WORKDIR /build

# protoc is required by the `contracts` build script (tonic-build).
RUN apt-get update \
    && apt-get install -y --no-install-recommends protobuf-compiler pkg-config \
    && rm -rf /var/lib/apt/lists/*

COPY . .

# Build fully OFFLINE from vendored crates (run `make vendor` first to populate
# ./vendor). The Docker VM's network to crates.io is unreliable, so vendoring
# avoids any crate downloads during the build.
RUN mkdir -p .cargo \
    && printf '[source.crates-io]\nreplace-with = "vendored-sources"\n\n[source.vendored-sources]\ndirectory = "vendor"\n' > .cargo/config.toml

# Binaries are copied out of the (cache-mounted) target dir into /build/bin so
# they persist in the image layer.
RUN --mount=type=cache,target=/build/target \
    if [ "$PROFILE" = "release" ]; then FLAG=--release; DIR=release; else FLAG=; DIR=debug; fi \
    && cargo build --offline $FLAG --workspace \
    && mkdir -p /build/bin \
    && cp target/$DIR/api-gateway \
          target/$DIR/user-service \
          target/$DIR/task-service \
          target/$DIR/realtime-service \
          target/$DIR/notification-worker \
          /build/bin/

# distroless/cc ships glibc + libgcc + ca-certificates already — no apt needed.
FROM gcr.io/distroless/cc-debian12 AS runtime
ARG APP
COPY --from=builder /build/bin/${APP} /usr/local/bin/app
ENTRYPOINT ["/usr/local/bin/app"]
