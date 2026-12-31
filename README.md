<p align="center">
  <a href="https://venturaproject.github.io/fieldwork/">
    <img src="doc/header.png" alt="Fieldwork: offline operations and branch synchronization" width="100%">
  </a>
</p>

<p align="center">
  <a href="https://venturaproject.github.io/fieldwork/">Project overview on GitHub Pages</a>
  · <a href="doc/architecture.md">Architecture</a>
  · <a href="#quick-start">Run locally</a>
</p>

Fieldwork is a reference application for exploring offline operations and
reliable synchronization in a multi-branch organization. The MVP starts with a
small, verifiable workflow: create a work order at a branch, persist it in
SQLite, and synchronize it with the central service without duplicating its
effect when requests are retried.

This is not an entity-per-service microservice architecture. It consists of a
central API, a local agent for each branch, and a decoupled web application.
Branches use independent SQLite databases; the central service uses PostgreSQL.

![Fieldwork dashboard showing branch fleet status and local operations](doc/dashboard-overview.png)

## Stack

- Central service and agents: Rust 2024, Axum, Tokio, and SQLx.
- Central service: PostgreSQL.
- Each agent: persistent SQLite.
- Frontend: React, TypeScript, Vite, and TanStack Query.
- Development: Docker Compose. Toxiproxy is reserved for network-failure
  scenarios.

## Quick start

Requirement: Docker with Compose.

```bash
cp .env.example .env
make up
```

Open the frontend behind Nginx at <http://localhost:8086>. Nginx serves the SPA
and routes `/agent/branch-1/`, `/agent/branch-2/`, and `/agent/branch-3/` to the
corresponding agent. The central service is available at
`http://localhost:8000`; agents are also directly accessible on ports `8101`,
`8102`, and `8103` for local diagnostics.

Run `make help` to see common commands. To stop services while preserving data:

```bash
docker compose -f compose.yml down
```

Run `make test-sync-response-loss` for isolated tests of a lost central receipt
and offline stock consumption across an agent restart and branch quota change.

To also delete the demo's persisted data:

```bash
docker compose -f compose.yml down -v
```

The first startup compiles Rust and downloads Node dependencies, so it may take
a while. Each branch has its own SQLite volume. Agents synchronize automatically
every two seconds and also expose an endpoint for requesting an immediate
attempt.

Deployed branches can be renamed or enabled/disabled from **Settings →
Application settings** (administrators only). The repeater can prepare new
branches; they remain pending and do not appear on the login screen until an
agent registers with that ID. Making a branch operational also requires
configuring its agent, credentials, volume, and proxy route. Outside local
development, configure a unique agent credential with
`FIELDWORK_AGENT_TOKEN_BRANCH_1`, etc. To revoke or rotate one, update the
credential in both the central service and its agent, then restart both
services.

## Demo access

The demo account has a global identity and a branch membership on each
provisioned agent:

- Email: `operator@fieldwork.local`
- Password: `local-demo-only`

These credentials are for local development only. They can be changed with
`FIELDWORK_DEMO_EMAIL` and `FIELDWORK_DEMO_PASSWORD` in `.env` before starting
the agents. Central authenticates the global identity and lists enabled branch
memberships. After authentication, the app opens the last authorized branch (or
the first available one) without showing a branch chooser on the login screen.
Users with multiple memberships can review and switch branches from their
profile; users with one membership see no branch-switching controls. Each agent
keeps an Argon2 credential cache and durable sessions in SQLite, and the browser
receives a separate `HttpOnly` cookie per branch session. The cache allows local
authentication during a central-service outage. Roles and permissions remain
specific to each branch.
The notification center stores user-scoped read state locally and includes a
one-time demo notification when `FIELDWORK_DEMO_NOTIFICATION=true` (the Compose
default).

## Repository layout

- `central/` — central API and PostgreSQL migrations.
- `agent/` — branch API, SQLite, and synchronization worker.
- `frontend/` — React interface.
- `integration-tests/` — Rust black-box runner for isolated Compose workflows.
- `doc/` — architecture, API, decisions, backend, frontend, and operations
  documentation.
- `compose.yml` — reproducible local demo.

## Current MVP status

Implemented: global identity login and branch memberships with local credential
caches; branch-specific administration of users, roles, and permissions;
`HttpOnly` sessions persisted in SQLite; atomic work-order and outbox
creation in SQLite; HTTP synchronization and transactional receipt/effect
persistence in PostgreSQL; central branch configuration; per-agent credentials
for registration and synchronization; rejected-work-order details and manual
retry; and bounded work-order listing with `limit`/`offset`. The agent retains
pending operations when the central service is unavailable. The notification
center persists user-scoped events and read state in the agent's SQLite
database. Central branch status includes agent heartbeats, queue counts and
recent sync time. Administrators can manage global identities and memberships,
review identity audit events, and inspect cache freshness. Rejected operations
include recovery guidance and support retry.

Stock includes a central generic catalog, integer quotas per branch, local
consumption with an outbox, and sync that preserves offline consumption when a
quota was reduced. Branch operators can consume from the Stock page; catalog
and quota setup uses the central admin API.

The **MCP connection** page exposes a branch-specific, read-only MCP endpoint.
Clients authenticate with OAuth Authorization Code + PKCE and receive only
`work_orders:read`; users approve access in Fieldwork before the client can query
work orders and sync overview.

The synchronization page can optionally request AI-generated operational
guidance. The branch agent reduces recent sync data to coarse count bands and
fixed error categories before central sends it to Groq, NVIDIA, or Free.ai. Work
order text, personal data, and record IDs are not sent. The result is advisory
only and never changes synchronization state; offline work continues if AI is
unavailable. Current access depends on provider free/trial tiers and quotas;
additional OpenAI-compatible APIs can be configured centrally. Direct Anthropic
Claude still needs a dedicated adapter or compatible gateway. All providers
remain subject to API, cost, and privacy reviews.

The development-only interactive fault panel can isolate the three local
branches or add latency; see `doc/operations.md` for activation and restoration.
High-volume simultaneous-writer load measurement is available with `make test-load`;
it reports local environment metrics rather than a production guarantee. The
isolated Rust integration runner covers lost receipts, eight competing central
inbox requests, concurrent local writes, sequence-collision recovery, agent
restart, and offline stock consumption. Production requires a central-only
superadmin secret and secure session cookies. Branch administration is scoped by
per-agent credentials; remaining production security gaps are tracked in the
OWASP security audit plan.

## Documentation

- [Project overview page source](site/index.html) · [Pages deployment notes](doc/site-deployment.md)
- [Technical documentation index](doc/README.md)
- [Architecture](doc/architecture.md)
- [Backend](doc/backend.md)
- [Frontend](doc/frontend.md)
- [HTTP API contract](doc/api.md)
- [Operations and security](doc/operations.md)
- [Security standard and audit plan](doc/security.md)
- [Design decisions and limitations](doc/design-principles.md)
