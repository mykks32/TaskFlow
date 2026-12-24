# Compute: ECS Fargate cluster, IAM roles, task definitions, services and autoscaling.

# Container Insights gives per-service CPU/memory metrics at a small extra cost.
resource "aws_ecs_cluster" "main" {
  name = local.name
  setting {
    name  = "containerInsights"
    value = "enabled"
  }
}

# Service Connect namespace: services reach each other by short name (user-service:50051) with no DNS or internal load balancer.
resource "aws_service_discovery_http_namespace" "main" {
  name = local.name
}

# Longer retention in prod for audits; short in dev/stg to cut cost.
resource "aws_cloudwatch_log_group" "svc" {
  for_each          = local.services
  name              = "/ecs/${local.name}/${each.key}"
  retention_in_days = var.ha ? 90 : 14
}

# Trust policy shared by the execution and task roles.
data "aws_iam_policy_document" "ecs_assume" {
  statement {
    actions = ["sts:AssumeRole"]
    principals {
      type        = "Service"
      identifiers = ["ecs-tasks.amazonaws.com"]
    }
  }
}

# Used by ECS to pull images, write logs and read the secret
resource "aws_iam_role" "exec" {
  name               = "${local.name}-exec"
  assume_role_policy = data.aws_iam_policy_document.ecs_assume.json
}

resource "aws_iam_role_policy_attachment" "exec" {
  role       = aws_iam_role.exec.name
  policy_arn = "arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy"
}

# Scoped to the one app secret, not secretsmanager:*.
resource "aws_iam_role_policy" "exec_secret" {
  name = "secret"
  role = aws_iam_role.exec.id
  policy = jsonencode({
    Version   = "2012-10-17"
    Statement = [{ Effect = "Allow", Action = "secretsmanager:GetSecretValue", Resource = aws_secretsmanager_secret.app.arn }]
  })
}

# Used by the running containers
resource "aws_iam_role" "task" {
  name               = "${local.name}-task"
  assume_role_policy = data.aws_iam_policy_document.ecs_assume.json
}

# The task role holds only what the app needs at runtime: remote-write to this AMP workspace.
resource "aws_iam_role_policy" "task_metrics" {
  name = "metrics"
  role = aws_iam_role.task.id
  policy = jsonencode({
    Version   = "2012-10-17"
    Statement = [{ Effect = "Allow", Action = "aps:RemoteWrite", Resource = aws_prometheus_workspace.main.arn }]
  })
}

# One task definition per service; the app container plus, for metrics services, the collector sidecar.
resource "aws_ecs_task_definition" "svc" {
  for_each                 = local.services
  family                   = "${local.name}-${each.key}"
  requires_compatibilities = ["FARGATE"]
  network_mode             = "awsvpc"
  cpu                      = var.cpu
  memory                   = var.memory
  execution_role_arn       = aws_iam_role.exec.arn
  task_role_arn            = aws_iam_role.task.arn

  container_definitions = jsonencode(concat(
    [{
      name      = each.key
      image     = "${local.registry}/${each.key}:${var.image_tag}"
      essential = true
      # Read-only root filesystem and no Linux capabilities limit what a compromised container can do.
      readonlyRootFilesystem = true
      linuxParameters        = { capabilities = { drop = ["ALL"] } }
      # Workers with port 0 expose nothing.
      portMappings = each.value == 0 ? [] : [
        { name = each.key, containerPort = each.value }
      ]
      environment = [for k, v in local.common_env : { name = k, value = v }]
      # Resolved by ECS at start from Secrets Manager (key selected with the :key:: suffix), so values never appear in the task definition.
      secrets = [for k in local.service_secrets[each.key] :
        { name = k, valueFrom = "${aws_secretsmanager_secret.app.arn}:${k}::" }
      ]
      logConfiguration = {
        logDriver = "awslogs"
        options = {
          awslogs-group         = aws_cloudwatch_log_group.svc[each.key].name
          awslogs-region        = var.region
          awslogs-stream-prefix = "app"
        }
      }
    }],
    # Sidecar: scrapes /metrics and sends it to Amazon Managed Prometheus
    contains(local.metrics_services, each.key) ? [{
      # The collector shares the task network, so it scrapes the app on localhost. essential = false so a collector crash does not kill the service.
      name      = "otel"
      image     = "public.ecr.aws/aws-observability/aws-otel-collector:v0.49.0"
      essential = false
      # Collector pipeline: scrape /metrics every 30s, tag with service and env, remote-write to AMP with SigV4 (task role).
      environment = [{ name = "AOT_CONFIG_CONTENT", value = yamlencode({
        extensions = { sigv4auth = { region = var.region } }
        receivers = { prometheus = { config = {
          global = { scrape_interval = "30s" }
          scrape_configs = [{
            job_name       = "taskflow"
            metrics_path   = "/metrics"
            static_configs = [{ targets = ["localhost:${each.value}"], labels = { service = each.key, env = var.env } }]
          }]
        } } }
        processors = { resourcedetection = { detectors = ["env", "ecs"] } }
        exporters = { prometheusremotewrite = {
          endpoint                         = "${aws_prometheus_workspace.main.prometheus_endpoint}api/v1/remote_write"
          auth                             = { authenticator = "sigv4auth" }
          resource_to_telemetry_conversion = { enabled = true }
        } }
        service = {
          extensions = ["sigv4auth"]
          pipelines = { metrics = {
            receivers  = ["prometheus"]
            processors = ["resourcedetection"]
            exporters  = ["prometheusremotewrite"]
          } }
        }
      }) }]
      logConfiguration = {
        logDriver = "awslogs"
        options = {
          awslogs-group         = aws_cloudwatch_log_group.svc[each.key].name
          awslogs-region        = var.region
          awslogs-stream-prefix = "otel"
        }
      }
    }] : []
  ))
}

# Services start at min_tasks; autoscaling then owns the count (see ignore_changes).
resource "aws_ecs_service" "svc" {
  for_each        = local.services
  name            = each.key
  cluster         = aws_ecs_cluster.main.id
  task_definition = aws_ecs_task_definition.svc[each.key].arn
  desired_count   = var.min_tasks
  launch_type     = "FARGATE"
  # Fail the apply if a deploy does not stabilize, so CD does not promote a broken release.
  wait_for_steady_state = true

  # Gives public services time to start before ALB health checks can kill them.
  health_check_grace_period_seconds = contains(keys(local.public), each.key) ? 60 : null

  # Automatically roll back a deployment whose tasks keep failing.
  deployment_circuit_breaker {
    enable   = true
    rollback = true
  }

  network_configuration {
    # Private subnets only; no public IP is assigned.
    subnets         = aws_subnet.private[*].id
    security_groups = [aws_security_group.app.id]
  }

  # Servers (port != 0) register under their own name; clients just resolve it.
  service_connect_configuration {
    enabled   = true
    namespace = aws_service_discovery_http_namespace.main.arn
    dynamic "service" {
      for_each = each.value == 0 ? [] : [each.value]
      content {
        port_name      = each.key
        discovery_name = each.key
        client_alias {
          dns_name = each.key
          port     = service.value
        }
      }
    }
  }

  # Only the public services are attached to a target group.
  dynamic "load_balancer" {
    for_each = contains(keys(local.public), each.key) ? [each.value] : []
    content {
      target_group_arn = aws_lb_target_group.public[each.key].arn
      container_name   = each.key
      container_port   = load_balancer.value
    }
  }

  lifecycle {
    # Autoscaling changes desired_count; do not reset it to min_tasks on every apply.
    ignore_changes = [desired_count]
  }

  # Create tasks only after routing, secrets, IAM and NAT egress exist, otherwise they fail to start and trip the circuit breaker.
  depends_on = [
    aws_lb_listener.http,
    aws_lb_listener.https,
    aws_lb_listener_rule.path,
    aws_secretsmanager_secret_version.app,
    aws_iam_role_policy.exec_secret,
    aws_iam_role_policy_attachment.exec,
    aws_route_table_association.private,
    aws_nat_gateway.main,
  ]
}

# Scale each service between min_tasks and max_tasks.
resource "aws_appautoscaling_target" "svc" {
  for_each           = local.services
  service_namespace  = "ecs"
  scalable_dimension = "ecs:service:DesiredCount"
  resource_id        = "service/${aws_ecs_cluster.main.name}/${aws_ecs_service.svc[each.key].name}"
  min_capacity       = var.min_tasks
  max_capacity       = var.max_tasks
}

resource "aws_appautoscaling_policy" "cpu" {
  for_each           = local.services
  name               = "cpu"
  policy_type        = "TargetTrackingScaling"
  service_namespace  = "ecs"
  scalable_dimension = aws_appautoscaling_target.svc[each.key].scalable_dimension
  resource_id        = aws_appautoscaling_target.svc[each.key].resource_id
  target_tracking_scaling_policy_configuration {
    # Keep average CPU near 65%, leaving headroom for spikes while new tasks start.
    target_value = 65
    predefined_metric_specification {
      predefined_metric_type = "ECSServiceAverageCPUUtilization"
    }
  }
}
