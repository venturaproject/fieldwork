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

## Remote MCP (read-only)

Each branch agent exposes an independent remote MCP resource at
`/agent/{branch}/api/mcp` through the public reverse proxy. The OAuth issuer and
discovery URLs use the same branch prefix. Clients should discover rather than
hard-code OAuth endpoints:

- `/.well-known/oauth-authorization-server/agent/{branch}`
- `/.well-known/oauth-protected-resource/agent/{branch}/api/mcp`
- `/api/oauth/register`
- `/api/oauth/authorize`, `/api/oauth/authorize/details`, and
  `/api/oauth/authorize/decision`
- `/api/oauth/token` and `/api/oauth/revoke`
- `/api/mcp` (JSON POST; GET returns `405`)

OAuth uses public dynamic registration and Authorization Code with PKCE (`S256`)
only. Redirect URIs must use HTTPS or loopback HTTP; client secrets are not
issued. Authorization requires an existing branch session and `work_orders:read`,
then presents explicit consent in the Fieldwork frontend. Access and refresh
tokens are opaque, stored as SHA-256 digests, branch-local, and user-bound.
Access tokens expire after 15 minutes; refresh tokens rotate and revocation
invalidates the client's tokens for that user. The agent rechecks the user's
current local permission for every MCP request.

The only tools are `search_work_orders`, `get_work_order`, and `sync_overview`.
They cannot create, retry, sync, or otherwise mutate data. Returned work-order
descriptions are exposed to the authorized MCP client; raw synchronization error
text is reduced to fixed categories. Treat external client prompts and results
as untrusted.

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
(`pending`, `sending`, `confirmed`, or `rejected`), `sync_error`, send attempts,
creation time, and last attempt time. Requires a session.

### `POST /api/v1/work-orders/:id/retry`

Accepts `{"reason":"..."}` and re-enqueues a rejected work order with a new
operation ID and sequence. A durable decision record stores the actor, reason,
previous operation, replacement operation, and timestamp in the same local
transaction. Requires `work_orders:create`; responds with `409` if the work
order is not rejected.

### `GET /api/v1/work-orders/:id/sync-history`

Returns the audit history of retry decisions, including actor, reason, operation
IDs, and decision time. Requires `work_orders:read`.

### `POST /api/v1/sync`

Requests an immediate attempt. Responds with the number of operations confirmed
during that attempt. Requires a session.

### Branch inventory

`GET /api/v1/inventory` requires `inventory:read`. The agent refreshes the
branch-specific catalog, quota, and central consumed total when central is
reachable; otherwise it returns the last SQLite snapshot. Each item includes
`id`, `name`, `unit`, `quota`, `consumed`, `pending`, `available`, and
`over_quota`. `consumed` is central-confirmed consumption known to the agent;
`pending` is local consumption not yet durably confirmed.

`POST /api/v1/inventory` requires `inventory:consume` and atomically records a
local consumption plus its outbox operation. `quantity` must be a positive
integer and must fit within the branch's last-known available quota. This works
offline after the agent has cached the branch inventory.

```json
{ "item_id": "uuid", "quantity": 3 }
```

`201` response:

```json
{
  "id": "consumption-uuid",
  "item_id": "uuid",
  "quantity": 3,
  "sync_status": "pending"
}
```

Once reconnected, the consumption is synchronized as an `inventory.consumed`
operation. Central records it once by stable operation/consumption ID. If the
current quota is now lower than cumulative consumption, central still accepts
the already-recorded consumption with detail `applied_over_quota`; the agent
shows the item as over quota. It is not retroactively rejected.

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
`GET /api/v1/admin/audit-events` accept a branch's `x-fieldwork-agent-token`
when proxied by the branch agent. Results and changes are restricted to that
branch's memberships; shared account profile/password changes require a central
superadmin. The agent also checks the local `identities:manage` permission.
Identity changes replace the membership set for the authenticated branch.
`CENTRAL_SUPERADMIN_TOKEN`, sent as `x-fieldwork-superadmin-token`, allows
central-wide identity and branch administration.

`GET /api/v1/admin/branches` returns only the authenticated branch to an agent
credential. `PUT` may update only that branch. Creating or deleting branches
requires the central superadmin credential.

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
responds with `outcome: duplicate`. Successful inventory operations can include
`detail: applied_over_quota` when the branch's current quota is below cumulative
consumption. Unsupported operations are recorded as rejected, and sequence
conflicts return a client error.

### `GET /api/v1/sync/sequence`

Requires `x-fieldwork-agent-token`. The branch is derived from the credential.
Returns `{"next_sequence": n}`, which follows the largest sequence already
recorded by central for that branch. Agents query this after a sequence
collision; this endpoint does not reserve the sequence.

### `GET /api/v1/work-orders`

Lists up to 200 central work orders. The local agent API supports paginated
work-order listing; the UI currently loads at most the latest 200.

### Central inventory administration

All central inventory catalog and quota administration endpoints require the
central-only `x-fieldwork-superadmin-token`. This credential is not installed
in branch agents.

- `GET /api/v1/admin/inventory/items` lists catalog entries (including inactive
  entries).
- `POST /api/v1/admin/inventory/items` creates an active catalog item:
  `{"name":"Filter A","unit":"units"}`. Names are 1–120 characters and units
  1–40 characters.
- `PUT /api/v1/admin/inventory/items/:id` updates `name`, `unit`, and optionally
  `active`.
- `DELETE /api/v1/admin/inventory/items/:id` deactivates the item; historical
  consumption remains.
- `PUT /api/v1/admin/inventory/quotas` assigns or replaces a branch quota:
  `{"branch_id":"branch-1","item_id":"uuid","quota":20}`. Quotas are
  non-negative integers.

### `GET /api/v1/inventory` (central)

Requires `x-fieldwork-agent-token`. The branch is derived from the credential.
Returns only active items with a quota assigned to that branch, including its
quota and cumulative consumption.

## Outstanding

Publish generated OpenAPI, formalize rejection codes, version the operation
schema, and return idempotency keys in error responses.
