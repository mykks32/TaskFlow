# Root module for one environment: providers, backend and the shared locals
# (ports, secrets, env) that the other files build on.

terraform {
  required_version = ">= 1.10"
  # Bucket, key and region are passed at init (-backend-config) so one config
  # serves every env; the bucket comes from bootstrap/.
  # use_lockfile gives S3-native state locking, no DynamoDB table needed.
  backend "s3" {
    use_lockfile = true
    encrypt      = true
  }
  # Pin major versions so a provider upgrade is a deliberate change.
  required_providers {
    aws    = { source = "hashicorp/aws", version = "~> 6.0" }
    random = { source = "hashicorp/random", version = "~> 3.6" }
  }
}

provider "aws" {
  region = var.region
  # Tag every resource for cost allocation and ownership.
  default_tags {
    tags = { Project = "taskflow", Environment = var.env, ManagedBy = "terraform" }
  }
}

data "aws_caller_identity" "me" {}
# Used to spread subnets across two AZs.
data "aws_availability_zones" "az" {
  state = "available"
}

locals {
  # Prefix for every resource name; keeps envs apart in one account.
  name = "taskflow-${var.env}"
  # Two AZs: the minimum for the ALB, RDS subnet groups and multi-AZ failover.
  azs = slice(data.aws_availability_zones.az.names, 0, 2)
  # ECR prefix created by bootstrap/; images are <registry>/<service>:<tag>.
  registry = "${data.aws_caller_identity.me.account_id}.dkr.ecr.${var.region}.amazonaws.com/taskflow"
  # HTTPS only when a certificate is supplied, so dev/stg can run plain HTTP.
  https = var.certificate_arn != ""

  # Listen ports, matching the *_PORT defaults in apps/*/src/main.rs.
  # 0 = no inbound traffic.
  services = {
    api-gateway         = 8080
    user-service        = 50051
    task-service        = 50052
    realtime-service    = 8082
    notification-worker = 0
  }

  # Services reachable through the load balancer. The gateway takes every
  # request except the WebSocket path, which goes straight to realtime-service.
  # paths = null marks the default (catch-all) route.
  public = {
    api-gateway      = { short = "gw", paths = null }
    realtime-service = { short = "rt", paths = ["/ws", "/ws/*"] }
  }

  # Services that serve Prometheus /metrics on their own port. Only these get
  # the collector sidecar, so gRPC-only services don't show up as "down".
  metrics_services = ["api-gateway"]

  # One RDS instance per data-owning service (database-per-service): a failure
  # or migration in one database cannot affect the other. The value is the
  # secret key that holds that database's connection URL.
  databases = {
    users = "USER_DATABASE_URL"
    tasks = "TASK_DATABASE_URL"
  }

  # Secret keys each service receives; mirrors what its main.rs reads.
  # Least privilege: a service never sees secrets it does not use.
  service_secrets = {
    api-gateway         = []
    user-service        = ["USER_DATABASE_URL", "JWT_SECRET"]
    task-service        = ["TASK_DATABASE_URL", "RABBITMQ_URL"]
    realtime-service    = ["REDIS_URL", "RABBITMQ_URL"]
    notification-worker = ["RABBITMQ_URL", "REDIS_URL"]
  }

  # Plain config every service gets. Service Connect resolves the short names.
  common_env = {
    RUST_LOG                   = var.rust_log
    LOG_FORMAT                 = "json"
    API_GATEWAY_PORT           = tostring(local.services["api-gateway"])
    USER_SERVICE_GRPC_PORT     = tostring(local.services["user-service"])
    TASK_SERVICE_GRPC_PORT     = tostring(local.services["task-service"])
    REALTIME_SERVICE_PORT      = tostring(local.services["realtime-service"])
    USER_SERVICE_ADDR          = "http://user-service:${local.services["user-service"]}"
    TASK_SERVICE_ADDR          = "http://task-service:${local.services["task-service"]}"
    NOTIFICATION_RETRY_BASE_MS = "1000"
  }
}
