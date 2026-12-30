# Initial HTTP contract

Agent endpoints for work orders and manual synchronization require the local
session cookie for that branch. Agents also use a per-agent credential to
register with the central service and submit operations. Central configuration
uses a separate administrative token.

## Branch agent

### `POST /api/v1/auth/login`

Request:

```json
{ "login": "operator@fieldwork.local", "password": "local-demo-only" }
```

On success, returns the branch identity, role, and permissions, and sets a
branch-specific `HttpOnly` cookie. Example credentials are for local
development only.

### `GET /api/v1/auth/me`

Returns the current session, or `401` if it is missing, expired, or revoked.

### `POST /api/v1/auth/logout`

Revokes the local session and removes the cookie.

### `GET /api/v1/auth/cache-status`

Requires a local branch session. Returns the last successful identity-cache
refresh, its age in seconds, and the 90-second freshness threshold. Local login
continues to use the cached credential when this value is stale.

### `POST /api/v1/work-orders`

Atomically creates a local work order and outbox record. Requires the branch's
session cookie.

```json
{ "description": "Inspect line 2 compressor" }
```

`201` response:

```json
{
  "id": "uuid",
  "branch_id": "branch-1",
  "description": "Inspect line 2 compressor",
  "sync_status": "pending",
  "sync_error": null
}
```

### `GET /api/v1/work-orders`

Lists the latest 200 work orders by default. Accepts `limit` (1–200) and
`offset`, for example `?limit=50&offset=100`. Each item includes `sync_status`
(`pending`, `confirmed`, or `rejected`) and `sync_error`. Requires a session.

### `POST /api/v1/work-orders/:id/retry`

Re-enqueues a rejected work order with a new operation ID and sequence.
Requires a session; responds with `409` if the work order is not rejected.

### `POST /api/v1/sync`

Requests an immediate attempt. Responds with the number of operations confirmed
during that attempt. Requires a session.

### `GET /api/v1/notifications`

Returns up to 50 notifications for the authenticated user and an `unread_count`.
Accepts `limit` (1–100). Notifications are stored locally by the branch agent.

### `POST /api/v1/notifications/:id/read`

Marks one of the authenticated user's notifications as read. Returns `404` if
the notification does not belong to that user or does not exist.

### `POST /api/v1/notifications/read-all`

Marks all of the authenticated user's notifications as read.

## Central service

### `GET /api/v1/branches/status`

Returns branch availability and runtime counters. An agent is considered online
when its last authenticated heartbeat was received within 60 seconds. The
response includes pending and rejected outbox counts, latest successful
synchronization, identity-cache refresh time, and available branch role names.

### `POST /api/v1/agent/status`

Authenticated with `x-fieldwork-agent-token`. Agents publish heartbeat and
runtime counters every 15 seconds. The central service derives the branch from
the credential.

### `POST /api/v1/agent/audit-events`

Authenticated with `x-fieldwork-agent-token`. Accepts up to 100 locally queued
branch sign-in events. Event IDs are idempotent; agents retain events until
central acknowledges the batch.

### Global identity administration

`GET`, `POST`, `PUT`, and `DELETE /api/v1/admin/identities` and
`GET /api/v1/admin/audit-events` require `x-fieldwork-admin-token`. In the UI,
branch administrators access these endpoints through their branch agent, which
checks the `identities:manage` permission before proxying. Identity changes
replace the supplied membership set; each membership contains a branch ID and
that branch's role names. Audit events include identity sign-ins and membership
changes.

### `POST /api/v1/auth/login`

Authenticates a global email/password and returns the account's enabled,
provisioned branch memberships. Returns `401` for invalid credentials and
`403` when the account has no available membership.

```json
{ "email": "operator@fieldwork.local", "password": "local-demo-only" }
```

### Agent identity-cache endpoints

`GET`, `POST`, `PUT`, and `DELETE /api/v1/agent/identity-users` require the
branch's `x-fieldwork-agent-token`. These endpoints synchronize a branch
membership and its role names. `POST /api/v1/agent/identity-users/bootstrap` is
used for one-time migration of existing local accounts and accepts an existing
Argon2 hash. Normal account creation accepts a plaintext password over the
trusted service connection; central hashes it before persistence.

### `POST /api/v1/sync/operations`

Request:

```json
{
  "operation_id": "stable-uuid",
  "branch_id": "branch-1",
  "sequence": 1,
  "operation_type": "work_order.created",
  "payload": {
    "work_order_id": "uuid",
    "description": "Inspect line 2 compressor"
  }
}
```

Requires `x-fieldwork-agent-token`. The central service derives the authenticated
branch from the credential and rejects a mismatch with `branch_id`. A new
receipt responds with `outcome: accepted`; a previously applied operation ID
responds with `outcome: duplicate` and `detail: applied`. Unsupported operations
are recorded as rejected, and sequence conflicts return a client error.

### `GET /api/v1/work-orders`

Lists up to 200 central work orders. The local agent API supports paginated
work-order listing; the UI currently loads at most the latest 200.

## Outstanding

Publish generated OpenAPI, formalize rejection codes, version the operation
schema, and return idempotency keys in error responses.
