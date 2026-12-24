# TaskFlow task runner. `make help` lists targets. Config comes from env/ (copy env.example/).

.DEFAULT_GOAL := help
APP ?=
# Also update: BINS in env.example/shared.env, docker/compose.yaml, cd.yml scan matrix, Terraform locals.
SERVICES := api-gateway user-service task-service realtime-service notification-worker

# Compose runs from the repo root so ./infrastructure and ./env paths resolve.
COMPOSE_BASE  := docker compose --project-directory . --env-file env/shared.env
COMPOSE_INFRA := $(COMPOSE_BASE) -f docker/compose.deps.yaml -f docker/compose.monitoring.yaml
COMPOSE       := $(COMPOSE_INFRA) -f docker/compose.yaml

# compose.yaml needs the `# Build` values even for down/ps; explain once instead of 30 Compose errors.
CHECK_BUILD_ENV = @test -f env/shared.env && grep -q '^BUILDER_IMAGE=' env/shared.env || { \
	echo "env/shared.env has no '\# Build' section: copy it from env.example/shared.env."; exit 1; }

# `--build-arg NAME` (no value) reads NAME from the shell, so only these six are passed, never passwords.
BUILD_ARG_NAMES := BUILDER_IMAGE RUNTIME_IMAGE APT_PACKAGES PROFILE BINS RUN_USER
BUILD_ARGS       = $(addprefix --build-arg ,$(BUILD_ARG_NAMES))

load_env = set -a && . ./$(1) && set +a
LOADENV  = $(call load_env,env/shared.env) && $(call load_env,env/$(APP).env)

.PHONY: help setup up stack vendor down restart logs ps build check fmt fmt-check lint test test-integration test-known-bugs test-api audit run run-all migrate migrate-all image \
        tf-fmt tf-check bootstrap ecr-login push tf-init plan deploy ecs-restart

help: ## Show available targets
	@grep -E '^[a-zA-Z_-]+:.*?## ' $(MAKEFILE_LIST) | \
		awk 'BEGIN{FS=":.*?## "}{printf "  \033[36m%-12s\033[0m %s\n", $$1, $$2}'

setup: ## Install required tooling (protoc, sqlx-cli)
	command -v protoc >/dev/null || brew install protobuf
	command -v sqlx   >/dev/null || cargo install sqlx-cli --no-default-features --features postgres,rustls

## ── Local Docker ──
up: ## Start infra + monitoring (no app services)
	$(COMPOSE_INFRA) up -d

vendor: ## Vendor crates into ./vendor for offline Docker builds
	cargo vendor vendor >/dev/null && echo "vendored → ./vendor"

# Debug build: faster and lighter on a laptop. Shell PROFILE overrides env/shared.env.
stack: vendor ## Build + run infra, monitoring and all services in Docker (debug)
	$(CHECK_BUILD_ENV)
	PROFILE=debug $(COMPOSE) up -d --build

down: ## Stop all containers
	$(CHECK_BUILD_ENV)
	$(COMPOSE) down

restart: ## Restart all running containers
	$(CHECK_BUILD_ENV)
	$(COMPOSE) restart

logs: ## Follow logs of all containers
	$(CHECK_BUILD_ENV)
	$(COMPOSE) logs -f

ps: ## Show container status
	$(CHECK_BUILD_ENV)
	$(COMPOSE) ps

## ── Rust workspace ──
build: ## Build all crates (release)
	cargo build --release --workspace

check: ## Type-check the workspace
	cargo check --workspace

fmt: ## Format all code
	cargo fmt --all

fmt-check: ## Verify formatting
	cargo fmt --all --check

lint: ## Run clippy across the workspace
	cargo clippy --workspace --all-targets

test: ## Run unit tests and in-process integration tests (no infra needed)
	cargo test --workspace

# Loads env/shared.env plus every service env file; no variable is set by two of them.
LOAD_ALL_ENV = $(call load_env,env/shared.env) && for f in $(addprefix env/,$(addsuffix .env,$(SERVICES))); do $(call load_env,$$f); done

# Integration tests run migrations and insert rows, so refuse non-local hosts unless
# TASKFLOW_TEST_ALLOW_REMOTE=1. Prints the variable name only, never its value.
REQUIRE_LOCAL_INFRA = for v in USER_DATABASE_URL TASK_DATABASE_URL REDIS_URL RABBITMQ_URL; do \
	  host=$$(eval echo "\$$$$v" | sed -E 's|^[a-z+]+://([^@/]*@)?([^:/?]+).*|\2|'); \
	  case "$$host" in localhost|127.0.0.1) ;; *) [ -n "$$TASKFLOW_TEST_ALLOW_REMOTE" ] || \
	    { echo "$$v does not point at localhost; integration tests write data. Set TASKFLOW_TEST_ALLOW_REMOTE=1 to override." >&2; exit 1; } ;; esac; \
	done

# The gateway end-to-end test also needs user-service and task-service on 50051/50052.
REQUIRE_APP_PORTS = cargo build -q -p healthcheck && for p in 50051 50052; do ./target/debug/healthcheck 127.0.0.1:$$p 2>/dev/null || \
	  { echo "nothing on 127.0.0.1:$$p; start the services with \`make stack\` (\`make up\` starts only infra)" >&2; exit 1; }; done

test-integration: ## Run integration tests against local infra + services (start them with `make stack`)
	@$(LOAD_ALL_ENV) && $(REQUIRE_LOCAL_INFRA) && $(REQUIRE_APP_PORTS) && \
	  cargo test --workspace --no-fail-fast -- --ignored --skip known_bug_

test-known-bugs: ## Run tests for open bugs; they fail until the bug is fixed (needs `make stack`)
	@$(LOAD_ALL_ENV) && $(REQUIRE_LOCAL_INFRA) && \
	  cargo test --workspace --no-fail-fast -- --ignored known_bug_

# Same pinned CLI version as CI (.github/workflows/ci.yml).
test-api: ## Run the Bruno API collection (bruno/) against the gateway (needs `make stack`)
	@cargo build -q -p healthcheck && ./target/debug/healthcheck http://127.0.0.1:8080/health 2>/dev/null || \
	  { echo "api-gateway is not up on 127.0.0.1:8080; start it with \`make stack\`" >&2; exit 1; }
	cd bruno && npx --yes @usebruno/cli@4.4.0 run --env local --exclude-tags=manual

audit: ## Check dependencies for known vulnerabilities (cargo install cargo-audit)
	cargo audit

run: ## Run a service on the host: make run APP=user-service
	@test -n "$(APP)" || { echo "usage: make run APP=<service>"; exit 1; }
	$(LOADENV) && cargo run -p $(APP)

run-all: ## Build then run every service on the host (Ctrl-C stops all)
	cargo build --workspace
	@trap 'kill 0' INT TERM; \
	for svc in $(SERVICES); do \
	  echo "▶ starting $$svc"; \
	  ( $(call load_env,env/shared.env); $(call load_env,env/$$svc.env); exec ./target/debug/$$svc ) & \
	done; \
	wait

## ── Database / images (pass APP=<service>) ──
migrate: ## Run sqlx migrations: make migrate APP=user-service
	@test -n "$(APP)" || { echo "usage: make migrate APP=<service>"; exit 1; }
	$(LOADENV) && \
	  case "$(APP)" in \
	    user-service) url="$$USER_DATABASE_URL" ;; \
	    task-service) url="$$TASK_DATABASE_URL" ;; \
	    *) echo "no database configured for $(APP)"; exit 1 ;; \
	  esac && \
	  sqlx migrate run --database-url "$$url" --source apps/$(APP)/migrations

migrate-all: ## Run migrations for all data-owning services
	$(MAKE) migrate APP=user-service
	$(MAKE) migrate APP=task-service

image: ## Build a service image locally: make image APP=user-service
	@test -n "$(APP)" || { echo "usage: make image APP=<service>"; exit 1; }
	$(CHECK_BUILD_ENV)
	$(call load_env,env/shared.env) && \
	docker build -f docker/Dockerfile $(BUILD_ARGS) --build-arg APP=$(APP) -t taskflow/$(APP) .

## ── AWS (Terraform · ECR · ECS Fargate) — see README "Deploying to AWS" ──
# ENV is dev | stg | prod; TAG is an image tag (CI uses the 7-char commit sha).
ENV        ?= dev
AWS_REGION ?= ap-south-1
TAG        ?= $(shell git rev-parse --short=7 HEAD 2>/dev/null)
TF_DIR     := infrastructure/terraform
TF         := terraform -chdir=$(TF_DIR)/app
ACCOUNT     = $(shell aws sts get-caller-identity --query Account --output text 2>/dev/null)
REGISTRY    = $(ACCOUNT).dkr.ecr.$(AWS_REGION).amazonaws.com
REQUIRE_AWS = @test -n "$(ACCOUNT)" || { echo "No AWS credentials: log in and retry."; exit 1; }

tf-fmt: ## Format Terraform
	terraform fmt -recursive $(TF_DIR)

tf-check: ## Validate Terraform (no cloud access needed)
	terraform fmt -check -recursive $(TF_DIR)
	for d in app bootstrap; do terraform -chdir=$(TF_DIR)/$$d init -backend=false -input=false && terraform -chdir=$(TF_DIR)/$$d validate || exit 1; done

bootstrap: ## One time, as admin: state bucket, ECR repos, GitHub OIDC roles (GITHUB_REPO=owner/repo)
	@test -n "$(GITHUB_REPO)" || { echo "usage: make bootstrap GITHUB_REPO=owner/repo"; exit 1; }
	terraform -chdir=$(TF_DIR)/bootstrap init
	terraform -chdir=$(TF_DIR)/bootstrap apply -var region=$(AWS_REGION) -var github_repo=$(GITHUB_REPO)

# Silent (@): the registry host contains the account ID, and this repo's CI logs are public.
ecr-login: ## Log Docker in to ECR
	$(REQUIRE_AWS)
	@aws ecr get-login-password --region $(AWS_REGION) | docker login -u AWS --password-stdin $(REGISTRY)

# What CD runs. Builds from the committed template so laptop and CD images match,
# never from ./vendor (may be stale). ECR tags are immutable, so existing ones are skipped.
push: ## Build + push release images to ECR: make push TAG=abc1234
	@test -n "$(TAG)" || { echo "TAG is empty"; exit 1; }
	@test ! -d vendor || { echo "./vendor exists; remove it first (rm -rf vendor)."; exit 1; }
	$(REQUIRE_AWS)
	@$(call load_env,env.example/shared.env) || exit 1; \
	test "$$PROFILE" = release || { echo "push needs PROFILE=release in env.example/shared.env"; exit 1; }; \
	for s in $(SERVICES); do \
	  if aws ecr describe-images --region $(AWS_REGION) --repository-name taskflow/$$s --image-ids imageTag=$(TAG) >/dev/null 2>&1; then \
	    echo "skip $$s:$(TAG) (already pushed)"; \
	  else \
	    echo "build + push $$s:$(TAG)"; \
	    docker buildx build --platform linux/amd64 -f docker/Dockerfile $(BUILD_ARGS) --build-arg APP=$$s \
	      -t $(REGISTRY)/taskflow/$$s:$(TAG) --push . || exit 1; \
	  fi; \
	done

tf-init:
	@test -n "$(TF_STATE_BUCKET)" || { echo "Set TF_STATE_BUCKET"; exit 1; }
	@case "$(ENV)" in dev|stg|prod) ;; *) echo "ENV must be dev, stg or prod"; exit 1 ;; esac
	$(TF) init -reconfigure -input=false \
	  -backend-config=bucket=$(TF_STATE_BUCKET) \
	  -backend-config=key=taskflow/$(ENV)/terraform.tfstate \
	  -backend-config=region=$(AWS_REGION)

TF_VARS = -var-file=env/$(ENV).tfvars -var region=$(AWS_REGION) -var image_tag=$(TAG)

plan: tf-init ## Preview changes: make plan ENV=stg TAG=abc1234
	$(TF) plan $(TF_VARS)

# Auto-approved only in CI (GitHub Actions sets CI=true).
deploy: tf-init ## Deploy a pushed tag: make deploy ENV=stg TAG=abc1234
	$(TF) apply -input=false $(if $(CI),-auto-approve) $(TF_VARS)

ecs-restart: ## Force a fresh rollout of every ECS service: make ecs-restart ENV=dev
	@for s in $(SERVICES); do \
	  aws ecs update-service --region $(AWS_REGION) --cluster taskflow-$(ENV) --service $$s --force-new-deployment >/dev/null \
	    && echo "restarted $$s" || exit 1; \
	done
