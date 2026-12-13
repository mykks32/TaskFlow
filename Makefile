.DEFAULT_GOAL := help
APP ?=

# Run compose from docker/ but anchored at the repo root so ./infrastructure
# resolves correctly. Compose substitutes variables from env/shared.env.
COMPOSE := docker compose --project-directory . -f docker/docker-compose.yml --env-file env/shared.env

# Source shared + per-service env, then export, for local (host) runs.
LOADENV = set -a && . ./env/shared.env && . ./env/$(APP).env && set +a

.PHONY: help setup up stack vendor down restart logs ps build check fmt fmt-check lint test run run-all migrate migrate-all image

help: ## Show available targets
	@grep -E '^[a-zA-Z_-]+:.*?## ' $(MAKEFILE_LIST) | \
		awk 'BEGIN{FS=":.*?## "}{printf "  \033[36m%-12s\033[0m %s\n", $$1, $$2}'

setup: ## Install required tooling (protoc, sqlx-cli)
	command -v protoc >/dev/null || brew install protobuf
	command -v sqlx   >/dev/null || cargo install sqlx-cli --no-default-features --features postgres,rustls

## ── Infrastructure (Postgres · Redis · RabbitMQ · Prometheus · Grafana) ──
up: ## Start infrastructure in the background
	$(COMPOSE) up -d

vendor: ## Vendor crates into ./vendor for offline Docker builds
	cargo vendor vendor >/dev/null && echo "vendored → ./vendor"

stack: vendor ## Build + run everything (infra + all services) in Docker (debug profile)
	BUILD_PROFILE=debug $(COMPOSE) --profile apps up -d --build

down: ## Stop infrastructure
	$(COMPOSE) down

restart: ## Restart infrastructure
	$(COMPOSE) restart

logs: ## Tail infrastructure logs
	$(COMPOSE) logs -f

ps: ## Show infrastructure status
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

test: ## Run all tests
	cargo test --workspace

run: ## Run a service: make run APP=user-service
	@test -n "$(APP)" || { echo "usage: make run APP=<service>"; exit 1; }
	$(LOADENV) && cargo run -p $(APP)

run-all: ## Build then run every service concurrently (Ctrl-C stops all)
	cargo build --workspace
	@trap 'kill 0' INT TERM; \
	for svc in api-gateway user-service task-service realtime-service notification-worker; do \
	  echo "▶ starting $$svc"; \
	  ( set -a; . ./env/shared.env; . ./env/$$svc.env; set +a; exec ./target/debug/$$svc ) & \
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

image: ## Build a service image: make image APP=user-service
	@test -n "$(APP)" || { echo "usage: make image APP=<service>"; exit 1; }
	docker build -f docker/Dockerfile --build-arg APP=$(APP) -t taskflow/$(APP) .
