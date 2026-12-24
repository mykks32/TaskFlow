# One-time, admin-run setup: Terraform state bucket, ECR repos and GitHub OIDC roles.
# Uses local state (it creates the state bucket), so keep this folder's state file safe.
terraform {
  required_version = ">= 1.10"
  required_providers {
    aws = { source = "hashicorp/aws", version = "~> 6.0" }
  }
}

provider "aws" {
  region = var.region
}

variable "region" {
  type        = string
  description = "AWS region for the state bucket and ECR repositories"
}

# Some newer repos put IDs in the OIDC subject ("owner@123/repo@456");
# use that form if role assumption is refused.
variable "github_repo" {
  type        = string
  description = "GitHub repository allowed to assume the deploy roles, as owner/repo"
}

data "aws_caller_identity" "me" {}

locals {
  # One ECR repository per service.
  services = ["api-gateway", "user-service", "task-service", "realtime-service", "notification-worker"]
  # OIDC subjects allowed to assume each role. The build role is limited to main;
  # deploy roles to jobs bound to that GitHub Environment, so its protection rules gate AWS access.
  subjects = {
    build = "repo:${var.github_repo}:ref:refs/heads/main"
    dev   = "repo:${var.github_repo}:environment:dev"
    stg   = "repo:${var.github_repo}:environment:stg"
    prod  = "repo:${var.github_repo}:environment:prod"
  }
}

# Holds app/ state for every env; the account ID and region keep the name globally unique.
resource "aws_s3_bucket" "state" {
  bucket = "taskflow-tfstate-${data.aws_caller_identity.me.account_id}-${var.region}"
}

# Versioning allows recovery from a corrupted or deleted state file.
resource "aws_s3_bucket_versioning" "state" {
  bucket = aws_s3_bucket.state.id
  versioning_configuration {
    status = "Enabled"
  }
}

# State contains generated secrets; never allow public access.
resource "aws_s3_bucket_public_access_block" "state" {
  bucket                  = aws_s3_bucket.state.id
  block_public_acls       = true
  block_public_policy     = true
  ignore_public_acls      = true
  restrict_public_buckets = true
}

resource "aws_ecr_repository" "svc" {
  for_each = toset(local.services)
  name     = "taskflow/${each.key}"
  # Immutable tags: a tag always means the same image, so promoting one tag across envs is safe.
  image_tag_mutability = "IMMUTABLE"
  image_scanning_configuration {
    # Scan every pushed image for known vulnerabilities.
    scan_on_push = true
  }
}

# Cap storage cost while keeping plenty of history for rollbacks.
resource "aws_ecr_lifecycle_policy" "svc" {
  for_each   = aws_ecr_repository.svc
  repository = each.value.name
  policy = jsonencode({ rules = [{
    rulePriority = 1
    description  = "Keep last 100 images"
    selection    = { tagStatus = "any", countType = "imageCountMoreThan", countNumber = 100 }
    action       = { type = "expire" }
  }] })
}

# If the account already has this provider, import it instead
resource "aws_iam_openid_connect_provider" "github" {
  url            = "https://token.actions.githubusercontent.com"
  client_id_list = ["sts.amazonaws.com"]
}

# One role per subject; GitHub Actions assumes it with short-lived OIDC tokens, so no long-lived AWS keys are stored in GitHub.
resource "aws_iam_role" "gha" {
  for_each = local.subjects
  name     = "gha-taskflow-${each.key}"
  assume_role_policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect    = "Allow"
      Action    = "sts:AssumeRoleWithWebIdentity"
      Principal = { Federated = aws_iam_openid_connect_provider.github.arn }
      Condition = { StringEquals = {
        # Both conditions are required: the audience must be STS and the subject must be exactly this repo/ref or environment.
        "token.actions.githubusercontent.com:aud" = "sts.amazonaws.com"
        "token.actions.githubusercontent.com:sub" = each.value
      } }
    }]
  })
}

# Build role can only push images to this project's repositories.
resource "aws_iam_role_policy" "build" {
  name = "ecr-push"
  role = aws_iam_role.gha["build"].id
  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [
      # GetAuthorizationToken does not support resource-level permissions.
      { Effect = "Allow", Action = "ecr:GetAuthorizationToken", Resource = "*" },
      {
        Effect = "Allow"
        Action = [
          "ecr:BatchCheckLayerAvailability", "ecr:BatchGetImage", "ecr:GetDownloadUrlForLayer",
          "ecr:DescribeImages", "ecr:InitiateLayerUpload", "ecr:UploadLayerPart",
          "ecr:CompleteLayerUpload", "ecr:PutImage"
        ]
        Resource = [for r in aws_ecr_repository.svc : r.arn]
      }
    ]
  })
}

# Broad on purpose so the first deploy works. Tighten later, or use
# one AWS account per environment.
resource "aws_iam_role_policy_attachment" "deploy" {
  for_each   = toset(["dev", "stg", "prod"])
  role       = aws_iam_role.gha[each.key].name
  policy_arn = "arn:aws:iam::aws:policy/PowerUserAccess"
}

# PowerUserAccess excludes IAM, so allow managing only roles named taskflow-<env>-* (not other roles in the account).
resource "aws_iam_role_policy" "deploy_iam" {
  for_each = toset(["dev", "stg", "prod"])
  name     = "app-roles"
  role     = aws_iam_role.gha[each.key].id
  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [
      {
        Effect = "Allow"
        Action = [
          "iam:CreateRole", "iam:DeleteRole", "iam:GetRole", "iam:TagRole", "iam:PassRole",
          "iam:PutRolePolicy", "iam:GetRolePolicy", "iam:DeleteRolePolicy",
          "iam:AttachRolePolicy", "iam:DetachRolePolicy", "iam:ListRolePolicies",
          "iam:ListAttachedRolePolicies", "iam:ListInstanceProfilesForRole"
        ]
        Resource = "arn:aws:iam::${data.aws_caller_identity.me.account_id}:role/taskflow-${each.key}-*"
      },
      # Needed the first time ECS, RDS and similar services are used in an account.
      { Effect = "Allow", Action = "iam:CreateServiceLinkedRole", Resource = "*" }
    ]
  })
}

output "state_bucket" {
  description = "State bucket name; pass it to terraform init -backend-config in app/"
  value       = aws_s3_bucket.state.bucket
}

output "role_arns" {
  description = "GitHub Actions role ARNs keyed by build, dev, stg and prod; used by the GitHub workflows to assume each role"
  value       = { for k, r in aws_iam_role.gha : k => r.arn }
}
