# Inputs for one environment; values live in env/<env>.tfvars.

variable "env" {
  type        = string
  description = "Environment name; prefixes every resource and selects the GitHub OIDC role"
  validation {
    condition     = contains(["dev", "stg", "prod"], var.env)
    error_message = "env must be dev, stg or prod."
  }
}

variable "region" {
  type        = string
  description = "AWS region to deploy into"
}

# Supplied by CD at deploy time (-var), so one image tag is promoted dev -> stg -> prod.
variable "image_tag" {
  type        = string
  description = "ECR image tag deployed to every service"
}

variable "vpc_cidr" {
  type        = string
  description = "VPC CIDR; use a distinct range per env so the VPCs can be peered later"
}

# The single switch between cheap single-AZ dev/stg and resilient prod.
variable "ha" {
  type        = bool
  description = "Multi-AZ NAT, database and cache, plus delete protection"
}

variable "cpu" {
  type        = number
  description = "Fargate task CPU units per service (1024 = 1 vCPU); must pair with a valid memory value"
}

variable "memory" {
  type        = number
  description = "Fargate task memory in MiB per service"
}

variable "min_tasks" {
  type        = number
  description = "Minimum (and initial) task count per service; use 2+ in prod to survive an AZ loss"
}

variable "max_tasks" {
  type        = number
  description = "Autoscaling ceiling per service"
}

variable "db_class" {
  type        = string
  description = "RDS instance class, applied to every service database"
}

variable "cache_class" {
  type        = string
  description = "ElastiCache node type for the Valkey replication group"
}

variable "mq_class" {
  type        = string
  description = "Amazon MQ instance type; mq.t3.micro is single-instance only, a cluster (ha) needs mq.m5.large or up"
}

variable "mq_engine_version" {
  type        = string
  default     = "3.13"
  description = "RabbitMQ version; check the versions Amazon MQ currently supports"
}

variable "rust_log" {
  type        = string
  description = "RUST_LOG filter for every service; verbose in dev, quiet in prod"
}

# Empty keeps the ALB on plain HTTP; prod refuses to plan without it (see the listener precondition).
variable "certificate_arn" {
  type        = string
  default     = ""
  description = "ACM certificate ARN for the HTTPS listener; empty serves HTTP only"
}

variable "alarm_email" {
  type        = string
  default     = ""
  description = "Address subscribed to the alerts SNS topic; empty skips the subscription"
}

variable "enable_grafana" {
  type        = bool
  default     = false
  description = "Needs IAM Identity Center enabled in the account"
}
