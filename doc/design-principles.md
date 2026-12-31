# Design decisions and limitations

## Initial decisions

- One central service and one repeated agent per branch; no service per entity.
- HTTP/JSON is sufficient for the first workflow. No message broker is used.
- The agent writes local data and its outbox in the same SQLite transaction.
- The demo operator session is stored locally per branch to allow authenticated
  operation without central connectivity.
- The central service receives an operation and applies its business effect in
  the same PostgreSQL transaction.
- The sync inbox/outbox uses a narrow in-process CQRS command/query bus; SQLx
  remains the persistence adapter, with no broker or event sourcing.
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
receipt, an agent restart, and a retry that leaves one central effect. The Rust
integration runner also launches eight simultaneous central inbox requests for
one sequence and two simultaneous local writes, then verifies FIFO re-sequencing
and one central effect per operation. It covers offline inventory consumption
across an agent restart and quota reduction too. `make test-load` now provides a
separate isolated workload with throughput and latency metrics, but results are
environment-specific and do not yet cover multi-agent reconnect storms.

## Planned evolution

1. Close the production security gaps in the OWASP ASVS-based
   [security audit plan](security.md), including login abuse controls, managed
   secrets, TLS, and audit retention/alerting.
2. Measure and control simultaneous branch reconnection with backoff and jitter.
3. Add catalog/quota management UI and inventory concurrency tests.
4. Evaluate optional AI guidance quality, provider data terms, and fallback
   behavior using a non-sensitive test corpus.
5. Extract further domain/use-case boundaries where behavior justifies it.
6. Instrument OpenTelemetry and Jaeger.

Do not introduce Kafka, Kubernetes, event sourcing, or expand CQRS beyond the
sync boundary without a demonstrated need.
