# Endpoints printed after apply and read by CD for smoke tests.

output "url" {
  description = "Public base URL of the API gateway"
  value       = "${local.https ? "https" : "http"}://${aws_lb.main.dns_name}"
}

output "websocket_url" {
  description = "WebSocket endpoint served by realtime-service through the ALB"
  value       = "${local.https ? "wss" : "ws"}://${aws_lb.main.dns_name}/ws"
}

output "prometheus_endpoint" {
  description = "Amazon Managed Prometheus endpoint; add it as a Grafana data source"
  value       = aws_prometheus_workspace.main.prometheus_endpoint
}

# one() yields null when enable_grafana is false.
output "grafana_url" {
  description = "Managed Grafana URL, or null when enable_grafana is false"
  value       = one(aws_grafana_workspace.main[*].endpoint)
}
