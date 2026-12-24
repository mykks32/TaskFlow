# Data stores: generated credentials, RDS per service, ElastiCache Valkey, Amazon MQ
# and the Secrets Manager secret that carries their connection URLs.

# Credentials are generated, never typed: they live only in state and Secrets Manager.
# special = false avoids characters that would break the connection URLs.
resource "random_password" "db" {
  for_each = local.databases
  length   = 32
  special  = false
}
resource "random_password" "redis" {
  length  = 32
  special = false
}
resource "random_password" "mq" {
  length  = 32
  special = false
}
resource "random_password" "jwt" {
  length  = 64
  special = false
}

# Private subnets only; the databases are never publicly reachable.
resource "aws_db_subnet_group" "main" {
  name       = local.name
  subnet_ids = aws_subnet.private[*].id
}

# PostgreSQL, one instance per service: independent schemas, scaling and blast radius.
# Services run their own sqlx migrations on startup.
resource "aws_db_instance" "main" {
  for_each          = local.databases
  identifier        = "${local.name}-${each.key}"
  engine            = "postgres"
  engine_version    = "16"
  instance_class    = var.db_class
  allocated_storage = 20
  # Storage autoscaling up to 100 GB.
  max_allocated_storage  = 100
  storage_encrypted      = true
  db_name                = "taskflow_${each.key}"
  username               = "taskflow"
  password               = random_password.db[each.key].result
  db_subnet_group_name   = aws_db_subnet_group.main.name
  vpc_security_group_ids = [aws_security_group.data.id]
  publicly_accessible    = false
  # HA (prod): standby in a second AZ, longer backups, delete protection and a final snapshot.
  # dev/stg skip all of these so teardown is quick and cheap.
  multi_az                  = var.ha
  backup_retention_period   = var.ha ? 14 : 1
  deletion_protection       = var.ha
  skip_final_snapshot       = !var.ha
  final_snapshot_identifier = "${local.name}-${each.key}-final"
}

# Redis (Valkey) for realtime pub/sub and presence; private subnets only.
resource "aws_elasticache_subnet_group" "main" {
  name       = local.name
  subnet_ids = aws_subnet.private[*].id
}

resource "aws_elasticache_replication_group" "main" {
  replication_group_id = local.name
  description          = local.name
  engine               = "valkey"
  engine_version       = "8.0"
  node_type            = var.cache_class
  # Prod runs a primary plus a replica with automatic failover; dev/stg run one node.
  num_cache_clusters         = var.ha ? 2 : 1
  automatic_failover_enabled = var.ha
  multi_az_enabled           = var.ha
  subnet_group_name          = aws_elasticache_subnet_group.main.name
  security_group_ids         = [aws_security_group.data.id]
  at_rest_encryption_enabled = true
  # TLS is required for the auth token to work, hence rediss:// in the secret.
  transit_encryption_enabled = true
  auth_token                 = random_password.redis.result
}

# RabbitMQ for task events.
# mq.t3.micro only supports SINGLE_INSTANCE; a cluster needs mq.m5.large or up.
resource "aws_mq_broker" "main" {
  broker_name    = local.name
  engine_type    = "RabbitMQ"
  engine_version = var.mq_engine_version
  # Take security patches automatically.
  auto_minor_version_upgrade = true
  host_instance_type         = var.mq_class
  deployment_mode            = var.ha ? "CLUSTER_MULTI_AZ" : "SINGLE_INSTANCE"
  publicly_accessible        = false
  # A single-instance broker uses one subnet; the cluster spans both.
  subnet_ids      = var.ha ? aws_subnet.private[*].id : [aws_subnet.private[0].id]
  security_groups = [aws_security_group.data.id]
  # Apply immediately in dev/stg; prod waits for the maintenance window to avoid a surprise restart.
  apply_immediately = !var.ha

  user {
    username = "taskflow"
    password = random_password.mq.result
  }

  logs {
    # Ship broker logs to CloudWatch.
    general = true
  }
}

# One JSON secret with every connection URL and the JWT key; ECS injects only the keys each service lists.
resource "aws_secretsmanager_secret" "app" {
  name = "${local.name}/app"
  # Prod keeps a 30-day recovery window; 0 in dev/stg lets a destroy and recreate reuse the name at once.
  recovery_window_in_days = var.ha ? 30 : 0
}

# URLs are built from the generated passwords and live endpoints; Postgres connections require TLS.
resource "aws_secretsmanager_secret_version" "app" {
  secret_id = aws_secretsmanager_secret.app.id
  secret_string = jsonencode(merge(
    {
      for k, key in local.databases : key =>
      "postgres://taskflow:${random_password.db[k].result}@${aws_db_instance.main[k].endpoint}/taskflow_${k}?sslmode=require"
    },
    {
      REDIS_URL = "rediss://:${random_password.redis.result}@${aws_elasticache_replication_group.main.primary_endpoint_address}:6379"
      # The broker endpoint is "amqps://host:5671"; add credentials and the default vhost.
      RABBITMQ_URL = "${replace(aws_mq_broker.main.instances[0].endpoints[0], "amqps://", "amqps://taskflow:${random_password.mq.result}@")}/%2f"
      JWT_SECRET   = random_password.jwt.result
    }
  ))
}
