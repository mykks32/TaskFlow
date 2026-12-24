# Edge: ALB, target groups, listeners, path routing and the WAF.

# Only the ALB is internet-facing; tasks stay in private subnets.
resource "aws_lb" "main" {
  name               = local.name
  load_balancer_type = "application"
  security_groups    = [aws_security_group.alb.id]
  subnets            = aws_subnet.public[*].id
  # Drops malformed headers to reduce HTTP request-smuggling risk.
  drop_invalid_header_fields = true
  # Protect prod from accidental destroy.
  enable_deletion_protection = var.ha
  # One hour so idle long-lived WebSocket connections are not cut.
  idle_timeout = 3600
}

# IP targets are required for Fargate awsvpc networking.
resource "aws_lb_target_group" "public" {
  for_each    = local.public
  name        = "${local.name}-${each.value.short}"
  port        = local.services[each.key]
  protocol    = "HTTP"
  target_type = "ip"
  vpc_id      = aws_vpc.main.id
  # Short drain time so deployments roll quickly.
  deregistration_delay = 30
  health_check {
    # Services must expose /health returning 200.
    path    = "/health"
    matcher = "200"
  }
}

# Forwards to the gateway while HTTPS is off, otherwise redirects to HTTPS.
resource "aws_lb_listener" "http" {
  load_balancer_arn = aws_lb.main.arn
  port              = 80
  protocol          = "HTTP"

  dynamic "default_action" {
    for_each = local.https ? [] : [1]
    content {
      type             = "forward"
      target_group_arn = aws_lb_target_group.public["api-gateway"].arn
    }
  }
  dynamic "default_action" {
    for_each = local.https ? [1] : []
    content {
      type = "redirect"
      redirect {
        port        = "443"
        protocol    = "HTTPS"
        status_code = "HTTP_301"
      }
    }
  }

  lifecycle {
    precondition {
      # Never serve production traffic over plain HTTP.
      condition     = var.env != "prod" || local.https
      error_message = "prod needs certificate_arn."
    }
  }
}

# Only created when a certificate is provided.
resource "aws_lb_listener" "https" {
  count             = local.https ? 1 : 0
  load_balancer_arn = aws_lb.main.arn
  port              = 443
  protocol          = "HTTPS"
  # TLS 1.3 preferred with TLS 1.2 fallback.
  ssl_policy      = "ELBSecurityPolicy-TLS13-1-2-2021-06"
  certificate_arn = var.certificate_arn
  # Everything not redirected goes to the gateway; /ws is routed by the rule below.
  default_action {
    type             = "forward"
    target_group_arn = aws_lb_target_group.public["api-gateway"].arn
  }
}

# Path routes (WebSocket -> realtime-service) on whichever listener serves traffic
resource "aws_lb_listener_rule" "path" {
  for_each     = { for k, v in local.public : k => v if v.paths != null }
  listener_arn = local.https ? aws_lb_listener.https[0].arn : aws_lb_listener.http.arn
  priority     = 10
  action {
    type             = "forward"
    target_group_arn = aws_lb_target_group.public[each.key].arn
  }
  condition {
    path_pattern {
      values = each.value.paths
    }
  }
}

# Basic edge protection in front of the ALB.
resource "aws_wafv2_web_acl" "main" {
  name  = local.name
  scope = "REGIONAL"
  # Allow by default; the rules below block abusive or malicious traffic.
  default_action {
    allow {}
  }

  rule {
    # Blocks an IP exceeding 2000 requests per 5 minutes (basic abuse and brute-force limit).
    name     = "rate-limit"
    priority = 1
    action {
      block {}
    }
    statement {
      rate_based_statement {
        limit              = 2000
        aggregate_key_type = "IP"
      }
    }
    visibility_config {
      cloudwatch_metrics_enabled = true
      metric_name                = "rate-limit"
      sampled_requests_enabled   = true
    }
  }

  rule {
    # AWS managed baseline rules (XSS, bad inputs, etc). override_action none keeps the rule group's own block actions.
    name     = "aws-common"
    priority = 2
    override_action {
      none {}
    }
    statement {
      managed_rule_group_statement {
        vendor_name = "AWS"
        name        = "AWSManagedRulesCommonRuleSet"
      }
    }
    visibility_config {
      cloudwatch_metrics_enabled = true
      metric_name                = "aws-common"
      sampled_requests_enabled   = true
    }
  }

  visibility_config {
    cloudwatch_metrics_enabled = true
    metric_name                = local.name
    sampled_requests_enabled   = true
  }
}

# Attach the WAF to the ALB.
resource "aws_wafv2_web_acl_association" "main" {
  resource_arn = aws_lb.main.arn
  web_acl_arn  = aws_wafv2_web_acl.main.arn
}
