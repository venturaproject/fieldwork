# System architecture

## Overview

```text
 Browser
    │ HTTP :8086
    ▼
 Nginx ───── / ─────────────► React / Vite
    │
    ├── /agent/branch-1/ ───► Branch agent 1 ── Branch 1 SQLite
    ├── /agent/branch-2/ ───► Branch agent 2 ── Branch 2 SQLite
    └── /agent/branch-3/ ───► Branch agent 3 ── Branch 3 SQLite
                                  │
                            HTTP/JSON + retries
                                  ▼
                            Central API ── PostgreSQL
```

Nginx is the browser entry point: it routes `/` to Vite and
`/agent/{branch}/` to that branch's agent. The frontend uses relative routes, so
UI-to-agent requests are same-origin. Compose also publishes API ports directly
for local diagnostics.

The application runs as one central service and one instance of the agent
binary per branch. Agents do not communicate with one another. The normal demo
connects agents directly to central. The isolated integration Compose override
routes branch 1 through Toxiproxy for the response-loss test.

## Data ownership

The central service owns accepted operations and the central work-order
projection. Each branch owns its local writes and outbox until it receives a
persisted confirmation from the central service. Agent registration and
synchronization use a per-agent credential; the central service derives the
authenticated branch from that credential and checks it against `branch_id`.

## Dependency direction

The backend should evolve toward inward-pointing dependencies:

```text
Axum / SQLx / HTTP adapters → use cases → domain
```

The initial cut keeps binaries small, but SQL queries and synchronization
coordination still live in transport modules. Domain/use-case extraction and
ports will be done alongside contract tests, before stock rules are introduced.
The code does not yet claim to enforce this separation.

## Flow and guarantee

1. The agent creates a work order and outbox entry in one SQLite transaction.
2. The synchronization worker sends an operation with a stable UUID.
3. The central service writes the receipt and business effect in one PostgreSQL
   transaction.
4. The central service responds after commit.
5. The agent marks the operation confirmed in SQLite.

Delivery is **at least once**. If the response is lost after commit, the agent
may resend; the operation primary key prevents applying the receipt twice. This
is not exactly-once delivery. `make test-sync-response-loss` verifies this
behavior across an agent restart. Sequence conflicts and business rejections
still need a more complete contract and integration tests.
