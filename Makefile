COMPOSE := docker compose -f compose.yml

.PHONY: help up down restart ps logs central-logs agent-logs test check clippy fmt frontend-install frontend-build lint health faults faults-stop test-sync-response-loss test-load clean-data

help: ## Show common commands
	@grep -E '^[a-zA-Z_-]+:.*## ' $(MAKEFILE_LIST) | awk 'BEGIN {FS = ":.*## "}; {printf "  make %-18s %s\n", $$1, $$2}'

up: ## Build and start the local demo in the background
	$(COMPOSE) up --build -d

down: ## Stop containers and preserve named volumes
	$(COMPOSE) down

restart: ## Restart the running demo
	$(COMPOSE) restart

ps: ## Show service status
	$(COMPOSE) ps -a

logs: ## Follow logs from all services
	$(COMPOSE) logs -f --tail=100

central-logs: ## Follow central API logs
	$(COMPOSE) logs -f --tail=100 central

agent-logs: ## Follow logs from all branch agents
	$(COMPOSE) logs -f --tail=100 agent-1 agent-2 agent-3

test: ## Run Rust unit tests inside the central Rust container
	$(COMPOSE) run --rm --no-deps central cargo test --workspace

check: ## Check all Rust workspace packages inside the container
	$(COMPOSE) run --rm --no-deps central cargo check --workspace

clippy: ## Run Clippy across all Rust workspace targets
	$(COMPOSE) run --rm --no-deps central sh -c 'rustup component add clippy && cargo clippy --workspace --all-targets -- -D warnings'

fmt: ## Format Rust workspace inside the container
	$(COMPOSE) run --rm --no-deps central sh -c 'rustup component add rustfmt && cargo fmt --all'

frontend-install: ## Install frontend dependencies inside Node container
	$(COMPOSE) run --rm --no-deps frontend sh -c 'corepack enable && pnpm install --frozen-lockfile'

frontend-build: ## Build frontend inside Node container
	$(COMPOSE) run --rm --no-deps frontend sh -c 'corepack enable && pnpm install --frozen-lockfile && pnpm build'

lint: ## Lint frontend inside Node container
	$(COMPOSE) run --rm --no-deps frontend sh -c 'corepack enable && pnpm install --frozen-lockfile && pnpm lint'

health: ## Check central and the three local agents
	@set -e; \
	for service in frontend=http://localhost:$${FIELDWORK_HTTP_PORT:-8086} central=http://localhost:8000 branch-1=http://localhost:8101 branch-2=http://localhost:8102 branch-3=http://localhost:8103; do \
		name=$${service%%=*}; url=$${service#*=}; path=/health; ready=0; \
		if [ "$$name" = frontend ]; then path=/; fi; \
		for attempt in $$(seq 1 60); do \
			if curl --fail --silent "$$url$$path" >/dev/null; then ready=1; break; fi; \
			sleep 2; \
		done; \
		if [ "$$ready" -eq 1 ]; then echo "$$name: ok"; else echo "$$name: not ready ($$url$$path)" >&2; exit 1; fi; \
	done

faults: ## Enable interactive development-only network fault controls
	docker compose -f compose.yml -f compose.faults.yml --profile faults up -d --force-recreate agent-1 agent-2 agent-3 frontend nginx

faults-stop: ## Disable interactive network fault controls and restore direct connections
	docker compose -f compose.yml -f compose.faults.yml --profile faults stop agent-1 agent-2 agent-3 frontend nginx toxiproxy
	$(COMPOSE) up -d --force-recreate agent-1 agent-2 agent-3 frontend nginx

test-sync-response-loss: ## Test response loss, sequence contention, and offline stock sync
	cargo run -p fieldwork-integration-tests

test-load: ## Measure central sync throughput and p50/p95/p99 latency in isolated Compose
	cargo run -p fieldwork-integration-tests --bin load-test

clean-data: ## Stop the demo and DELETE its database and branch volumes
	$(COMPOSE) down -v
