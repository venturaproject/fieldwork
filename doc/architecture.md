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
routes branch 1 through Toxiproxy for response-loss and offline-inventory tests.

Optional sync guidance follows a separate, read-only path:

```text
Browser → branch agent (session + permission check; coarsen local metrics)
        → central AI gateway (branch credential; cooldown/circuit breaker)
        → configured inference provider
```

Only count bands and fixed error-category bands reach the provider. The response
is advisory, is not persisted as operational state, and cannot invoke tools or
change work orders. The provider path is not a dependency of normal offline or
synchronization workflows.

## Data ownership

The central service owns the generic inventory catalog, branch quotas, accepted
operations, and central work-order/inventory projections. Each branch owns local
writes and its durable outbox until it receives a persisted confirmation. The
agent also keeps a local inventory snapshot so consumption can continue without
central connectivity. Agent registration, inventory reads, and operation sync
use a per-agent credential; central derives the branch from that credential and
checks it against `branch_id`.

## Dependency direction

The backend should evolve toward inward-pointing dependencies:

```text
Axum / SQLx / HTTP adapters → use cases → domain
```

The initial cut keeps binaries small, but SQL queries and synchronization
coordination still live in transport modules. Domain/use-case extraction and
ports will be done alongside contract tests. The code does not yet claim to
enforce this separation.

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
behavior across an agent restart. On a sequence collision, the agent queries
central's next sequence and atomically re-sequences pending outbox operations in
local FIFO order, then retries with stable operation IDs.

The synchronization core uses a narrow in-process CQRS boundary: the agent's
`SyncBus` separates outbox queries from state-changing commands, and central's
`InboxBus` handles operation commands separately from sequence queries. These
buses are application code, not a message broker.

## Inventory flow

1. Central administrators create generic catalog items and assign integer
   quotas per branch through the central admin API.
2. The branch agent refreshes its assigned catalog, quotas, and central
   consumption totals and retains the snapshot in SQLite.
3. A branch operator's consumption and `inventory.consumed` outbox entry commit
   in the same SQLite transaction. The local quota check uses the last-known
   snapshot plus local pending consumption.
4. On reconnect, central applies the operation once and compares cumulative
   branch consumption with the current quota. A quota reduction does not erase
   or reject consumption that already occurred offline; an excess is recorded
   and exposed as `over_quota`.
5. Agents have no stock-transfer or inter-branch synchronization path.
