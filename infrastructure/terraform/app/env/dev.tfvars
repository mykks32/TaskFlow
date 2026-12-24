# dev environment values; see variables.tf for each input.

env      = "dev"
vpc_cidr = "10.10.0.0/16"
# Single-AZ everything: cheapest, and data loss is acceptable in dev.
ha = false
# Smallest Fargate size (0.25 vCPU / 0.5 GB).
cpu    = 256
memory = 512
# One task per service; no redundancy needed in dev.
min_tasks = 1
max_tasks = 2
# Burstable Graviton instances keep dev cost low.
db_class    = "db.t4g.micro"
cache_class = "cache.t4g.micro"
# mq.t3.micro is single-instance only, which matches ha = false.
mq_class = "mq.t3.micro"
# Verbose logs for debugging.
rust_log = "debug"
