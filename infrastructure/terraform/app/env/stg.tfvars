# stg environment values; see variables.tf for each input.

env      = "stg"
vpc_cidr = "10.20.0.0/16"
# Single-AZ to save cost; stg only needs to mirror prod's configuration, not its availability.
ha = false
# Mid-size tasks so load tests are closer to prod.
cpu    = 512
memory = 1024
# One task at rest, scaling to 3 under test load.
min_tasks = 1
max_tasks = 3
# One step above dev to expose sizing problems before prod.
db_class    = "db.t4g.small"
cache_class = "cache.t4g.micro"
# mq.t3.micro is single-instance only, which matches ha = false.
mq_class = "mq.t3.micro"
# Prod-like detail without debug noise.
rust_log = "info"
