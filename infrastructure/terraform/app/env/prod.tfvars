# prod environment values; see variables.tf for each input.

env      = "prod"
vpc_cidr = "10.30.0.0/16"
# Multi-AZ NAT, RDS, cache and broker, plus delete protection and longer backups.
ha = true
# 1 vCPU / 2 GB per task for production traffic.
cpu    = 1024
memory = 2048
# At least two tasks so the loss of one AZ or a deploy does not cause downtime.
min_tasks = 2
max_tasks = 8
# Larger instances for production load.
db_class    = "db.t4g.medium"
cache_class = "cache.t4g.small"
# A multi-AZ RabbitMQ cluster requires mq.m5.large or up.
mq_class = "mq.m5.large"
# Warnings and errors only, to limit log volume and cost.
rust_log = "warn"
