# Operations and security

## Local demo

```bash
cp .env.example .env
make up
```

The UI is available at `http://localhost:8086` through Nginx. Each agent exposes
an API on its local port. The central service can be inspected at
`http://localhost:8000/api/v1/work-orders`. Do not use sensitive data.

The local development account is `operator@fieldwork.local` /
`local-demo-only`; it can be configured with `FIELDWORK_DEMO_EMAIL` and
`FIELDWORK_DEMO_PASSWORD`. Do not reuse or publish these credentials.
Compose also seeds a one-time test notification for the configured demo account
by default. Set `FIELDWORK_DEMO_NOTIFICATION=false` to disable it.

## Persistence and restart

PostgreSQL and each SQLite database use separate Compose volumes. Restarting a
container without removing volumes preserves state. `docker compose down -v`
deliberately removes the demo data.

## Current security and limitations

- Identity and password are global in central PostgreSQL; branch memberships
  and roles/permissions remain branch-scoped. Agents cache credential hashes and
  memberships locally for offline login. Branch user changes require central
  availability and propagate to other agents on their next cache sync. There is
  a global identity UI available to branch administrators through the agent;
  central stores an audit trail for identity sign-ins and membership changes.
- Agent availability is based on an authenticated 15-second heartbeat; central
  marks an agent offline after 60 seconds without contact. Local identity-cache
  freshness is visible in the account profile. Access revocation cannot reach a
  disconnected agent until it reconnects.
- Registration and synchronization require a distinct credential per agent;
  `branch_id` must match the authenticated branch. Central configuration uses a
  separate administrative token, proxied by agents after they authorize the
  local user. These demo secrets are not a production credential-management
  system.
- The UI and agents use Nginx and same-origin requests; agent APIs do not enable
  CORS for calls from other origins.
- Do not store real secrets in Compose files or the repository.
- Production would require TLS between the browser, agents, and central service,
  secure credential rotation and revocation, and server-side access controls.
  Local configuration is loaded from environment variables; rotating an agent
  requires updating its token in both the central service and the corresponding
  agent.
- Work-order responses are capped at 200 records per request with `limit` and
  `offset`. Work orders and operations are not automatically deleted: the
  retention period requires a business decision and an archival policy.
- The normal demo routes agents directly to central. The isolated integration
  Compose override routes branch 1 through Toxiproxy; the UI has no fault
  controls.

## Response-loss integration test

Run `make test-sync-response-loss` to launch the Rust integration-test runner.
The runner starts an isolated Compose project with PostgreSQL, the central API,
Toxiproxy, and branch 1. It allows a work-order request to reach central and
drops the response after the transaction commits. It restarts the agent while
the operation is pending, removes the toxic, retries synchronization, and
verifies that the local operation is confirmed while PostgreSQL contains
exactly one work order and receipt.

The same isolated run launches eight simultaneous central inbox requests against
one branch sequence and verifies that central accepts one and rejects the other
seven as conflicts. It also queues two simultaneous local writes, removes the
collision, and verifies that the agent re-sequences and confirms both without
loss or duplicate effects. The inventory scenario caches a branch quota, blocks
agent-to-central traffic, records consumption locally, restarts the agent,
reduces the central quota, then reconnects and verifies that consumption is
preserved and marked over quota. This is bounded concurrency coverage, not a
high-volume stress test. The runner removes its isolated containers, network,
and database volumes; dedicated Cargo registry and target volumes are retained
for faster subsequent runs.

## Initial inventory setup

Inventory is configured centrally; branch operators can view and consume their
assigned stock from **Stock**. Use the central admin token from `.env` for
catalog and quota changes (load `.env` into your shell first). Create a generic
item:

```sh
set -a; . ./.env; set +a
curl -X POST http://localhost:8000/api/v1/admin/inventory/items \
  -H "x-fieldwork-admin-token: $FIELDWORK_CENTRAL_ADMIN_TOKEN" \
  -H 'content-type: application/json' \
  -d '{"name":"Filter A","unit":"units"}'
```

Use the returned item `id` to assign a non-negative integer quota to a branch:

```sh
curl -X PUT http://localhost:8000/api/v1/admin/inventory/quotas \
  -H "x-fieldwork-admin-token: $FIELDWORK_CENTRAL_ADMIN_TOKEN" \
  -H 'content-type: application/json' \
  -d '{"branch_id":"branch-1","item_id":"ITEM_UUID","quota":20}'
```

The agent refreshes the branch catalog from central when the Stock view is
opened. It retains the latest snapshot locally for offline consumption. Local
consumption and its outbox operation are committed together; central deduplicates
by operation ID. If the quota was reduced while a branch was offline, already
recorded consumption is retained, synced, and shown as over quota rather than
rejected. There are no stock transfers between branches.
