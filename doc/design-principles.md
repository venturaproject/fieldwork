# Design decisions and limitations

## Initial decisions

- One central service and one repeated agent per branch; no service per entity.
- HTTP/JSON is sufficient for the first workflow. No message broker is used.
- The agent writes local data and its outbox in the same SQLite transaction.
- The demo operator session is stored locally per branch to allow authenticated
  operation without central connectivity.
- The central service receives an operation and applies its business effect in
  the same PostgreSQL transaction.
- Delivery is at least once with deduplication by stable ID; it is not exactly
  once.
- Each branch has its own integer stock quota. Offline consumption uses the
  branch's last-known quota snapshot. There are no transfers or global
  availability promises.

## Verified limitations

The code implements branch-local login and sessions, local work-order creation,
and basic synchronization. Agent tests cover authentication, branch-cookie
isolation, persistence across restart, rejected work-order retry, and bounded
listing. Notification delivery and read state are stored locally and are
idempotent per event and user. Central tests cover per-agent credential
handling. `make test-sync-response-loss` verifies a central commit with a lost
receipt, an agent restart, and a retry that leaves one central effect. There is
also integration coverage for offline inventory consumption across an agent
restart and quota reduction. There is still no integration coverage under
concurrent sequence conflicts. The schema stores outbox sequence numbers, but
the domain does not yet enforce a complete ordering and conflict-resolution
policy.

## Planned evolution

1. Define and test the outbox sequence-conflict policy.
2. Extract domain and use cases from HTTP/SQL adapters.
3. Instrument OpenTelemetry and Jaeger.
4. Add inventory catalog/quota management to the UI and broaden stock
   concurrency tests.

Do not introduce Kafka, Kubernetes, event sourcing, or full CQRS without a
demonstrated need.
