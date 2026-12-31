# Fieldwork MCP

Fieldwork exposes a remote, stateless MCP endpoint over Streamable HTTP for each
branch agent. It is intentionally read-only and uses OAuth Authorization Code
with PKCE (`S256`) so a user can approve branch-scoped access in the existing
Fieldwork frontend.

## Resource and discovery

The local development resource for branch 1 is:

```text
http://localhost:8086/agent/branch-1/api/mcp
```

Use the **MCP connection** page to copy the selected branch URL. The public URL
must be reachable by both the browser and the MCP client and use the same public
origin as the Fieldwork frontend so the browser's branch session can be used
during consent. For a remote
deployment, configure each agent's `MCP_PUBLIC_URL` to its external HTTPS base
URL (Compose exposes `FIELDWORK_MCP_PUBLIC_URL_BRANCH_1`, `_2`, and `_3`). Do not
use a localhost URL for a remote MCP client.

The branch-prefixed discovery documents and OAuth routes are:

- `/.well-known/oauth-authorization-server/agent/{branch}`
- `/.well-known/oauth-protected-resource/agent/{branch}/api/mcp`
- `{branch-base}/api/oauth/register`
- `{branch-base}/api/oauth/authorize`
- `{branch-base}/api/oauth/token`
- `{branch-base}/api/oauth/revoke`
- `{branch-base}/api/mcp`

Clients should follow the discovery metadata. MCP requests are JSON POSTs; GET
is unsupported (`405`). The service is stateless and does not issue MCP session
IDs or API client secrets.

## OAuth and access

The authorization server supports public dynamic registration and OAuth
Authorization Code with PKCE (`S256`). Registered redirect URIs must use HTTPS,
or HTTP on loopback for native clients. Users authenticate with their existing
Fieldwork branch session and see a consent page naming the client and requested
scope.

Only `work_orders:read` is supported. Both initial consent and every MCP request
require the user's current local permission for that scope. MCP access and
refresh tokens are opaque, stored as SHA-256 digests in that branch's SQLite
database, and bound to the user and registered client. Access tokens expire
after 15 minutes; refresh tokens rotate. Revoking a token invalidates that
client's tokens for the user at that branch. Removing the user also removes
their local grants.

The tools are:

- `search_work_orders` — status/text filters with bounded pagination.
- `get_work_order` — retrieve one work order by its UUID.
- `sync_overview` — status totals and fixed error-category totals for at most
  the latest 200 work orders.

No create, retry, synchronize, inventory-consume, or administrative tools are
registered. Work-order descriptions are returned to a client after the user
approves the read scope. Raw synchronization error text is never included in
MCP results; it is mapped to fixed categories. Treat client prompts and
work-order descriptions as untrusted data.

## Local client setup

In the MCP client, add a remote HTTP server using the copied URL and select OAuth
authentication. The client should discover metadata, register itself, open a
browser for Fieldwork sign-in/consent, and complete PKCE. No static client ID or
secret needs to be configured manually.

For local development, the browser and MCP client must run on the same host as
the Compose stack. Production requires HTTPS and an externally reachable
`MCP_PUBLIC_URL` for each branch agent.
The deployment reverse proxy must route both branch-qualified `/.well-known`
paths from the OAuth discovery metadata to the matching agent.
