# Frontend

## Branch context

The login screen does not ask users to choose a branch. After successful
authentication, the app opens the last authorized branch or the first available
branch. Users with more than one authenticated branch membership can see those
branches and switch context from their profile; users with one membership do
not see branch-list or switching UI. One branch remains active at a time.

All user-visible copy, including form help, validation, errors, empty states,
tooltips, and accessible names, must use translation keys in both Spanish and
English. Keep the key sets in `frontend/src/i18n/language.tsx` in parity; the
English catalog is typed against the Spanish catalog so missing or extra keys
fail the frontend type-check.

The SPA lives in `frontend/` and uses React, TypeScript, Vite, React Router, and
TanStack Query. `/login` authenticates against central and opens local sessions
for authorized branches; `/admin` checks the active agent session before
mounting operational screens. In Compose, the app is accessed through Nginx
(`http://localhost:8086`), which routes `/agent/branch-{1,2,3}/` to the
corresponding branch agent.

Each agent issues a branch-specific `HttpOnly` cookie, and the frontend does not
store session tokens. The user can switch between branch contexts authorized at
login.

## Branch inventory

The **Stock** screen reads the active branch's catalog, quota, consumed amount,
pending local consumption, and available quantity from that branch agent. It
allows positive whole-unit consumption only up to the last-known locally
available quota. The agent can refresh the central snapshot while online and
falls back to its persisted snapshot while offline. Pending quantities remain
visible and reduce local availability. If central lowers a quota below existing
consumption, the UI labels the item as over quota; it does not hide or reverse
the recorded consumption.

Catalog creation and branch quota assignment are not currently exposed in the
branch UI; they use the protected central inventory administration API described
in [the HTTP contract](api.md#central-inventory-administration) and
[operations guide](operations.md#initial-inventory-setup).

The frontend is a demo tool, not a security boundary: identity and permissions
are managed locally by each branch agent. Route screens live under `features/`,
application composition and the shell live under `app/`, and reusable
primitives live under `shared/`.

Run the frontend locally:

```bash
cd frontend
pnpm install
pnpm dev
```
