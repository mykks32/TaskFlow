---
paths:
  - "crates/contracts/**"
---

# Shared contracts (gRPC + events)

- Every service depends on this crate, so a change here can break all of them.
- Backward compatible only: add fields with new tags and new RPCs; never
  renumber, rename or remove a field, or change its type. Retire a field with
  `reserved`.
- Packages stay versioned (`user.v1`, `task.v1`); a breaking change means a new
  `v2` package alongside `v1`.
- New `.proto`: register in `build.rs` (`compile_protos`) and `src/lib.rs`
  (`tonic::include_proto!`).
- Event payload change: update every producer and consumer (today:
  task-service publishes, notification-worker consumes; grep for the type) and
  keep the `routing_key` constant.
- Verify with `cargo check --workspace`, not just `-p contracts`.
