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
- Each branch will have its own stock quota when stock is implemented. There is
  no offline transfer or global availability promise.

## Verified limitations

The code implements branch-local login and sessions, local work-order creation,
and basic synchronization. Agent tests cover authentication, branch-cookie
isolation, persistence across restart, rejected work-order retry, and bounded
listing. Notification delivery and read state are stored locally and are
idempotent per event and user. Central tests cover per-agent credential
handling. There is still no
integration coverage proving behavior after response loss following commit or
under concurrent sequence conflicts. The schema stores outbox sequence numbers,
but the domain does not yet enforce a complete ordering and conflict-resolution
policy.

## Planned evolution

1. Integration tests for durable outbox behavior, idempotent retry, and network
   failure.
2. Extract domain and use cases from HTTP/SQL adapters.
3. Instrument OpenTelemetry and Jaeger; connect Toxiproxy to the real request
   path.
4. Add centralized identity, branch-configurable policies, and revocable
   credentials between agents and the central service.
5. Add assigned stock and local concurrency rules, with tests.

Do not introduce Kafka, Kubernetes, event sourcing, or full CQRS without a
demonstrated need.
