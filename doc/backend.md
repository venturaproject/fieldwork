# Backend

## Packages

- `central`: Axum API, PostgreSQL, and SQLx migrations.
- `branch-agent`: local Axum API, SQLite storage, and synchronization worker.
- `integration-tests`: Rust black-box runner for isolated Compose workflows;
  it uses Docker Compose and HTTP but is not part of the production services.

## Synchronization command/query buses

The outbox and inbox paths have a deliberately narrow CQRS slice. The agent's
`SyncBus` exposes typed queries for pending operations and commands to confirm,
reject, or re-sequence them. Receipt confirmation is idempotent locally: the
outbox row must transition from `pending` before its work-order or inventory
projection is updated. Immediately before a send it transitions to `sending`
and records the attempt timestamp/count; interrupted sends remain retryable.
Work-order retry decisions keep the rejected operation and add an audit row
containing the actor, reason, old/new operation IDs, and decision time.

Central's `InboxBus` processes receive-operation commands, while its query
returns the next sequence for an authenticated branch. Receive processing takes
a branch-scoped PostgreSQL advisory lock, checks operation-ID deduplication
before sequence uniqueness, and commits the receipt with the business effect.
The query does not reserve a sequence, so a racing writer can still cause a
conflict; agents keep operations pending and retry after re-sequencing.

This is an in-process command/query boundary over SQLx, not a generic mediator
framework, broker, event store, or full application-wide CQRS rewrite.

Local sessions have an absolute offline lifetime configured with
`FIELDWORK_OFFLINE_SESSION_TTL_SECONDS` (60–28800, default 28800). Production
requires an explicit 32-character-minimum central admin secret, stores its hash
centrally, and issues `Secure` cookies. The admin proxy still relies on a shared
secret and is not a replacement for scoped administrator identities.

The current contracts exchange JSON over HTTP. The central service uses
`received_operations` as the durable inbox for the synchronization protocol.
Idempotent receipt and business writes happen in one PostgreSQL transaction.
Inventory lives in `inventory_items`, `branch_inventory_quotas`, and
`inventory_consumptions`; each agent has SQLite `inventory_cache` and
`inventory_consumptions` tables alongside its shared `outbox`.

## Global identity and local branch sessions

Central PostgreSQL stores one identity per normalized email and a membership
record per branch. Passwords are Argon2-hashed centrally. Each branch agent
periodically synchronizes its memberships, branch roles, and password hashes to
SQLite through its branch-scoped agent credential. Initial demo users are
bootstrapped from each branch; when the same email exists in multiple branches,
the first central password hash becomes canonical and is copied back to agents.

The browser authenticates against central to discover enabled memberships, then
opens local sessions for the available authorized branches without presenting a
branch chooser during login. It enters the last-used authorized branch, or the
first available branch; users with multiple memberships can switch context from
their profile. If central is unavailable, the UI attempts the local agent caches
and exposes only branches that authenticate the supplied credentials. SQLite
stores only the SHA-256 digest of each opaque session token;
the browser receives a branch-specific `HttpOnly`, `SameSite=Lax` cookie that
lasts eight hours. Work-order and manual-sync handlers validate sessions
locally. User identity and password are global; roles and permissions remain
branch-specific. User administration initiated at a branch requires central
availability, and cache propagation to other agents is periodic.

Agents publish an authenticated runtime heartbeat every 15 seconds. Central
stores last contact, last successful sync, pending/rejected outbox counts, role
names, and identity-cache refresh time. A branch is considered online for 60
seconds after its last heartbeat. Password changes revoke local sessions on the
next successful identity-cache refresh; removing a branch membership deletes
the cached local user and cascades its sessions. Offline agents cannot receive
revocations, so the profile page reports cache age and the expected 90-second
freshness threshold.

Central stores identity sign-in and membership-administration events in
`identity_audit_events`. Branch administrators can access the global identity
management UI through an agent; each agent verifies its local
`identities:manage` permission before proxying with the central admin
credential. Membership roles are checked against the role names last reported
by the target branch agent. Branch agents durably queue successful and failed
local session sign-ins while offline and forward those events to central with
stable event IDs after connectivity returns.

## Local development without Compose

Requires Rust and an accessible PostgreSQL instance:

```bash
DATABASE_URL=postgres://... cargo run -p central
BRANCH_ID=branch-1 SQLITE_PATH=branch-1.db CENTRAL_URL=http://localhost:8000 \
  cargo run -p branch-agent
```

The central service applies migrations at startup. The agent creates its SQLite
tables at startup. Compose uses separate volumes for its three agent instances.

## Synchronization worker

The worker fetches up to 50 pending operations per cycle and sends them in
sequence order. HTTP errors leave an operation pending and increment its
attempt count; transport errors also leave it pending, but do not yet increment
the count. The loop uses increasing backoff with simple jitter. Rejection state
is stored in the local outbox and exposed on the work order.

The protocol still needs clearer classification of transient errors and
high-volume stress tests with simultaneous writers. `make test-load` runs a
bounded isolated central-inbox load and reports throughput plus p50/p95/p99/max
latency as JSON. It does not yet measure agent reconnect storms. The separate
integration scenario launches eight competing central inbox requests on one
sequence, then two simultaneous local writes; it verifies conflict responses,
FIFO re-sequencing, and exactly one application per operation.

## Inventory and offline consumption

Central inventory administration is protected by the central admin token.
Catalog items are generic (name and unit), quotas are non-negative integer
values per branch, and consumption quantities are positive integers. The branch
agent fetches only active catalog entries with a quota for its authenticated
branch. It refreshes this snapshot when the inventory API is read, and serves
the saved snapshot when central is unreachable.

The local consume handler checks `quota - consumed - pending` against the
requested quantity, then inserts both a local consumption row and its
`inventory.consumed` outbox operation in one SQLite transaction. Central
authenticates the branch, persists the consumption and receipt atomically, and
deduplicates retries. If the central quota has fallen below the resulting
cumulative consumption, the operation remains accepted with
`applied_over_quota`; the local projection marks the branch item over quota.
Quota changes do not undo or reject an offline consumption that has already
happened.

The isolated Compose integration test exercises a local inventory snapshot,
blocked agent-to-central traffic, consumption across an agent restart, a central
quota reduction, and the final over-quota confirmation.

Run the black-box workflows with `make test-sync-response-loss`. The runner is
Rust so orchestration and HTTP assertions use the backend's language; it invokes
Docker Compose as an external test dependency. Ordinary `make test` runs only
the package unit tests and does not require the integration environment.

## Local notifications

The agent stores notification records in SQLite and scopes them to local users.
Rejected synchronization operations create one notification per branch user in
the same transaction as the rejection state; a unique event key prevents
duplicates when an operation is retried. Read state is per user. The demo
notification is seeded once when `FIELDWORK_DEMO_NOTIFICATION=true` and a demo
account is configured.
