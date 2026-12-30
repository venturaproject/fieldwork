# Backend

## Packages

- `central`: Axum API, PostgreSQL, and SQLx migrations.
- `branch-agent`: local Axum API, SQLite storage, and synchronization worker.

The current contracts exchange JSON over HTTP. The central service uses
`received_operations` as the durable inbox for the synchronization protocol.
Idempotent receipt and writes to `work_orders` happen in one PostgreSQL
transaction.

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

The protocol still needs hardening: clearer classification of transient errors,
persisting attempts before each send, permanent per-branch sequence rules, and
tests for mutation and reordering.

## Local notifications

The agent stores notification records in SQLite and scopes them to local users.
Rejected synchronization operations create one notification per branch user in
the same transaction as the rejection state; a unique event key prevents
duplicates when an operation is retried. Read state is per user. The demo
notification is seeded once when `FIELDWORK_DEMO_NOTIFICATION=true` and a demo
account is configured.
