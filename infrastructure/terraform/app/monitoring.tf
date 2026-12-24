# Alerting and observability: SNS topic, AMP workspace and alert routing, CloudWatch
# alarms and optional Managed Grafana.

# Single topic that CloudWatch alarms and AMP alerts both publish to.
resource "aws_sns_topic" "alerts" {
  name = "${local.name}-alerts"
}

resource "aws_sns_topic_subscription" "email" {
  # Skipped when no address is set. The recipient must confirm the subscription email.
  count     = var.alarm_email == "" ? 0 : 1
  topic_arn = aws_sns_topic.alerts.arn
  protocol  = "email"
  endpoint  = var.alarm_email
}

# Lets only CloudWatch and AMP in this account publish (SourceAccount condition prevents confused-deputy use).
resource "aws_sns_topic_policy" "alerts" {
  arn = aws_sns_topic.alerts.arn
  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect    = "Allow"
      Principal = { Service = ["aps.amazonaws.com", "cloudwatch.amazonaws.com"] }
      Action    = ["sns:Publish", "sns:GetTopicAttributes"]
      Resource  = aws_sns_topic.alerts.arn
      Condition = { StringEquals = { "AWS:SourceAccount" = data.aws_caller_identity.me.account_id } }
    }]
  })
}

# Amazon Managed Prometheus: receives metrics from the collector sidecar.
resource "aws_prometheus_workspace" "main" {
  alias = local.name
}

# Same alerts.yml as local Prometheus, so alert rules are defined once.
resource "aws_prometheus_rule_group_namespace" "main" {
  name         = "services"
  workspace_id = aws_prometheus_workspace.main.id
  data         = file("${path.module}/../../prometheus/alerts.yml")
}

# Routes every AMP alert to the SNS topic.
resource "aws_prometheus_alert_manager_definition" "main" {
  workspace_id = aws_prometheus_workspace.main.id
  definition = yamlencode({
    alertmanager_config = yamlencode({
      route = { receiver = "sns" }
      receivers = [{ name = "sns", sns_configs = [{
        topic_arn = aws_sns_topic.alerts.arn
        sigv4     = { region = var.region }
      }] }]
    })
  })
}

locals {
  # CPU and free-storage alarms for every service database
  db_alarms = merge([for k in keys(local.databases) : {
    # Sustained CPU above 80%.
    "db-${k}-cpu" = {
      namespace = "AWS/RDS", metric = "CPUUtilization", stat = "Average",
      op        = "GreaterThanThreshold", threshold = 80,
      dims      = { DBInstanceIdentifier = aws_db_instance.main[k].identifier }
    }
    # Under 5 GB free (storage autoscaling caps at 100 GB).
    "db-${k}-storage" = {
      namespace = "AWS/RDS", metric = "FreeStorageSpace", stat = "Minimum",
      op        = "LessThanThreshold", threshold = 5000000000,
      dims      = { DBInstanceIdentifier = aws_db_instance.main[k].identifier }
    }
  }]...)
}

# ALB and database alarms. Two 5-minute periods must breach before alarming, to ignore blips.
resource "aws_cloudwatch_metric_alarm" "this" {
  for_each = merge({
    # More than 20 server errors from targets.
    alb-5xx = {
      namespace = "AWS/ApplicationELB", metric = "HTTPCode_Target_5XX_Count", stat = "Sum",
      op        = "GreaterThanThreshold", threshold = 20,
      dims      = { LoadBalancer = aws_lb.main.arn_suffix }
    }
    # Any unhealthy gateway target.
    unhealthy-gateway = {
      namespace = "AWS/ApplicationELB", metric = "UnHealthyHostCount", stat = "Maximum",
      op        = "GreaterThanThreshold", threshold = 0,
      dims      = { LoadBalancer = aws_lb.main.arn_suffix, TargetGroup = aws_lb_target_group.public["api-gateway"].arn_suffix }
    }
  }, local.db_alarms)
  alarm_name          = "${local.name}-${each.key}"
  namespace           = each.value.namespace
  metric_name         = each.value.metric
  statistic           = each.value.stat
  comparison_operator = each.value.op
  threshold           = each.value.threshold
  dimensions          = each.value.dims
  period              = 300
  evaluation_periods  = 2
  # No data (e.g. no traffic) is not an alarm.
  treat_missing_data = "notBreaching"
  alarm_actions      = [aws_sns_topic.alerts.arn]
  ok_actions         = [aws_sns_topic.alerts.arn]
}

# After apply: add AMP as a data source and import
# infrastructure/grafana/provisioning/dashboards/taskflow.json
# Optional Managed Grafana; role grants read-only query access to AMP.
resource "aws_iam_role" "grafana" {
  count = var.enable_grafana ? 1 : 0
  name  = "${local.name}-grafana"
  assume_role_policy = jsonencode({
    Version   = "2012-10-17"
    Statement = [{ Effect = "Allow", Action = "sts:AssumeRole", Principal = { Service = "grafana.amazonaws.com" } }]
  })
}

resource "aws_iam_role_policy_attachment" "grafana" {
  count      = var.enable_grafana ? 1 : 0
  role       = aws_iam_role.grafana[0].name
  policy_arn = "arn:aws:iam::aws:policy/AmazonPrometheusQueryAccess"
}

resource "aws_grafana_workspace" "main" {
  count               = var.enable_grafana ? 1 : 0
  name                = local.name
  account_access_type = "CURRENT_ACCOUNT"
  # Sign-in through IAM Identity Center; no local users.
  authentication_providers = ["AWS_SSO"]
  # We supply the role (instead of service-managed) so access is limited to AMP queries.
  permission_type = "CUSTOMER_MANAGED"
  role_arn        = aws_iam_role.grafana[0].arn
  data_sources    = ["PROMETHEUS"]
}
