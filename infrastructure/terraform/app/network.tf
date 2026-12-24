# Network: VPC, public/private subnets, NAT, routing and the security groups
# that chain ALB -> app -> data.

# DNS hostnames are required to resolve RDS, ElastiCache and MQ endpoints.
resource "aws_vpc" "main" {
  cidr_block           = var.vpc_cidr
  enable_dns_hostnames = true
  tags                 = { Name = local.name }
}

resource "aws_internet_gateway" "main" {
  vpc_id = aws_vpc.main.id
}

# Public subnets hold only the ALB and NAT gateways; no application task runs here.
resource "aws_subnet" "public" {
  count             = 2
  vpc_id            = aws_vpc.main.id
  cidr_block        = cidrsubnet(var.vpc_cidr, 8, count.index)
  availability_zone = local.azs[count.index]
  tags              = { Name = "${local.name}-public-${count.index}" }
}

# Private subnets (no public IPs) hold tasks and every data store; the only way in is through the ALB.
resource "aws_subnet" "private" {
  count             = 2
  vpc_id            = aws_vpc.main.id
  cidr_block        = cidrsubnet(var.vpc_cidr, 8, count.index + 10)
  availability_zone = local.azs[count.index]
  tags              = { Name = "${local.name}-private-${count.index}" }
}

# One NAT gateway in dev/stg to save cost; one per AZ in prod so an AZ outage does not cut off egress for the other AZ.
resource "aws_eip" "nat" {
  count  = var.ha ? 2 : 1
  domain = "vpc"
}

resource "aws_nat_gateway" "main" {
  count         = var.ha ? 2 : 1
  allocation_id = aws_eip.nat[count.index].id
  subnet_id     = aws_subnet.public[count.index].id
  depends_on    = [aws_internet_gateway.main]
}

resource "aws_route_table" "public" {
  vpc_id = aws_vpc.main.id
  route {
    cidr_block = "0.0.0.0/0"
    gateway_id = aws_internet_gateway.main.id
  }
}

# One table per AZ so each private subnet can route through the NAT in its own AZ when ha is on.
resource "aws_route_table" "private" {
  count  = 2
  vpc_id = aws_vpc.main.id
  route {
    cidr_block = "0.0.0.0/0"
    # Without ha there is a single NAT, so both tables point at index 0.
    nat_gateway_id = aws_nat_gateway.main[var.ha ? count.index : 0].id
  }
}

resource "aws_route_table_association" "public" {
  count          = 2
  subnet_id      = aws_subnet.public[count.index].id
  route_table_id = aws_route_table.public.id
}

resource "aws_route_table_association" "private" {
  count          = 2
  subnet_id      = aws_subnet.private[count.index].id
  route_table_id = aws_route_table.private[count.index].id
}

# Internet-facing; only web ports are open. WAF filters the traffic.
resource "aws_security_group" "alb" {
  name   = "${local.name}-alb"
  vpc_id = aws_vpc.main.id
  dynamic "ingress" {
    for_each = [80, 443]
    content {
      from_port   = ingress.value
      to_port     = ingress.value
      protocol    = "tcp"
      cidr_blocks = ["0.0.0.0/0"]
    }
  }
  egress {
    from_port   = 0
    to_port     = 0
    protocol    = "-1"
    cidr_blocks = ["0.0.0.0/0"]
  }
}

# Tasks accept traffic only from the ALB (on the public services' ports) and from each other.
resource "aws_security_group" "app" {
  name   = "${local.name}-app"
  vpc_id = aws_vpc.main.id
  dynamic "ingress" {
    for_each = keys(local.public)
    content {
      from_port       = local.services[ingress.value]
      to_port         = local.services[ingress.value]
      protocol        = "tcp"
      security_groups = [aws_security_group.alb.id]
    }
  }
  # Allow all TCP between tasks in this group: Service Connect and gRPC calls use the service ports directly.
  ingress {
    from_port = 0
    to_port   = 65535
    protocol  = "tcp"
    self      = true
  }
  # Egress is open so tasks can reach ECR, Secrets Manager, CloudWatch and AMP through the NAT.
  egress {
    from_port   = 0
    to_port     = 0
    protocol    = "-1"
    cidr_blocks = ["0.0.0.0/0"]
  }
}

# Data stores accept connections only from the app tasks.
resource "aws_security_group" "data" {
  name   = "${local.name}-data"
  vpc_id = aws_vpc.main.id
  dynamic "ingress" {
    # Postgres, Redis and AMQPS.
    for_each = [5432, 6379, 5671]
    content {
      from_port       = ingress.value
      to_port         = ingress.value
      protocol        = "tcp"
      security_groups = [aws_security_group.app.id]
    }
  }
}
