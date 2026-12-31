# Security standard and audit plan

This document defines the security baseline for Fieldwork and records the
current gaps that must be closed before a production security claim. It is an
engineering checklist, not a penetration-test report or a claim of OWASP
certification.

## Standards and scope

- **OWASP Top 10:2025** is the risk-awareness index. It is not a complete
  verification checklist.
- **OWASP ASVS 5.0.0, Level 2** is the proposed verification baseline for the
  browser application, APIs, and central/branch services. Confirm applicability
  requirement by requirement; keep ASVS identifiers in security tickets and
  tests.
- **OWASP API Security Top 10:2023** supplements ASVS for the central and
  branch-agent APIs.
- Use the **OWASP Cheat Sheet Series** for implementation decisions and
  security-sensitive reviews.

The scope includes the React application, Nginx ingress, branch agents and
SQLite stores, central API and PostgreSQL, agent-to-central synchronization,
Compose/deployment, CI, dependencies, and operational procedures.

## Security invariants

These are mandatory regardless of implementation:

1. **Deny by default.** Every non-public handler requires authentication and
   authorization. A frontend route or hidden button is never an authorization
   control.
2. **Authorize every object and operation.** Derive branch scope from the
   authenticated credential/session, not request JSON, path, or query
   parameters. Check it on reads as well as writes.
3. **Least privilege and separation of duties.** Branch credentials can affect
   their own branch only. Central break-glass credentials are never sent to or
   stored by agents or browsers.
4. **Safe session handling.** Use opaque, unpredictable session identifiers;
   store only a verifier/hash; expire sessions; revoke them on logout and
   credential changes. Production cookies must be `Secure`, `HttpOnly`, and
   have an appropriate `SameSite` policy.
5. **Validate at the trust boundary.** Parse and validate every request,
   constrain sizes/ranges, reject unknown or cross-scope values, and use
   parameterized database queries. Never trust a client-side schema check.
6. **Fail closed.** Missing, malformed, expired, or unverifiable credentials
   are denied. Infrastructure failures must not turn into authorization
   success or leak secrets, SQL, stack traces, or sensitive payloads.
7. **Protect secrets and data.** Secrets come from a deployment secret manager,
   are scoped and rotatable, and are not logged. Production traffic uses TLS;
   data stores and backups receive access controls and encryption appropriate
   to their sensitivity.
8. **Auditable security events.** Record authentication, authorization,
   membership/role changes, administrative actions, and sync decisions with
   actor, branch, outcome, and timestamp. Do not log passwords, tokens, cookies,
   or full sensitive payloads. Alert on actionable patterns.
9. **Security checks run continuously.** Changes to auth, authorization,
   persistence, dependencies, CI, and deployment include tests and review of
   relevant ASVS/API Top 10 items.

## Current implementation snapshot

The following describes the repository, not a production deployment:

- Passwords are hashed with Argon2. Sessions use random opaque tokens and the
  local SQLite store keeps token digests. Session cookies are `HttpOnly` and
  `SameSite=Lax`; `Secure` is enabled when `FIELDWORK_ENV=production`.
- Central agent credentials are branch-scoped and hashed in process memory;
  branch administrative proxy requests use the branch credential. A separate
  central superadmin token is required for global operations and is not
  configured in branch agents.
- Local identity authorization is checked by the agent. Offline sessions have
  a configurable 60–28800 second absolute lifetime (default eight hours).
  Revocation at a disconnected branch is delayed until reconnect or expiry.
- Remote MCP is separately authorized per branch with OAuth Authorization Code
  + PKCE, a user-bound consent record, opaque hashed tokens, refresh rotation,
  revocation, and a per-request check of the user's current `work_orders:read`
  permission. The MCP surface has read tools only; descriptions are disclosed
  to the approved client, while raw sync errors are reduced to fixed categories.
- Login/security events and identity changes have audit paths. Agent audit
  delivery is queued for retry.
- The sync-guidance pilot forwards only coarse status-count bands and fixed
  error-category bands to central AI providers. The agent drops work-order
  descriptions, raw error text, personal data, and record/branch identifiers
  before forwarding. This is data minimization/de-identification, not a formal
  guarantee of anonymity; treat aggregates as operationally sensitive.
- AI inference is optional, rate-limited per branch, has bounded concurrency and
  timeouts, uses provider-specific circuit breakers/fallback order, and returns
  a suggestion only. Provider/model identifiers are returned for transparency.
  Provider retention and regional processing terms still need review before
  sending production data.
- The current provider set is Groq, NVIDIA NIM, and Free.ai; free/developer/trial
  access is account-dependent, quotas and pricing can change, and Free.ai may
  consume a paid token balance. OpenAI GPT or Anthropic Claude can be added only
  after provider-specific adapter/format, pricing, privacy, retention, and
  fallback reviews. "OpenAI-compatible" must not be assumed to mean every
  provider implements the same API or data policy.
- The CI workflow runs Rust format/check/tests/Clippy and frontend lint/tests/
  architecture/build. It does not currently provide a complete dependency,
  container, secret, DAST, or SAST security gate.
- The checked-in Nginx configuration is a **development** configuration. It is
  not a production TLS/security-header configuration. Compose uses demo
  credentials and does not provide production TLS, secret management, network
  isolation, backup policy, or encrypted storage.
- There is no demonstrated login throttling/lockout, global request rate limit,
  formal CSRF token defense, central request-body limit, or documented audit
  retention/alerting policy. These need explicit design and tests.
- The offline cache and queues improve availability but extend the period and
  locations in which identity/operational data exists. Define retention,
  deletion, device access, backup, and breach-response policies.

Do not treat the current application as production-ready solely because
individual controls above exist. Offline operation and local credentials are
particularly important parts of the threat model.

## OWASP Top 10:2025 mapping

| Risk | Fieldwork requirements and audit questions |
| --- | --- |
| **A01 Broken Access Control** | Enforce branch/object/role scope in every handler. Test cross-branch reads, writes, enumeration, role changes, and superadmin-only routes. Keep authorization server-side and deny by default. |
| **A02 Security Misconfiguration** | Separate development and production configs. Production must use TLS, safe headers, restricted network exposure, non-demo secrets, hardened database/users, and no development fault endpoints. Reject weak/missing required production configuration at startup. |
| **A03 Software Supply Chain Failures** | Review and minimize dependencies; use lockfiles and reproducible installs; automate vulnerability/license review; pin CI actions to immutable revisions; protect workflow permissions and release artifacts; review container base images and provenance. |
| **A04 Cryptographic Failures** | Use maintained password hashing and TLS libraries. Set explicit password-hash parameters and upgrade strategy. Protect secrets, backups, and persistent data; use cryptographic randomness; never invent crypto or expose raw tokens. |
| **A05 Injection** | Use SQLx/SQLite parameter binding; validate path, query, and JSON input; keep frontend output escaped; avoid shell interpolation and unsafe HTML. Add negative tests for SQL/HTML/header/path injection and malformed JSON. |
| **A06 Insecure Design** | Maintain data-flow and trust-boundary diagrams. Threat-model offline sessions, branch identity cache, central admin, retries/idempotency, quotas, and cross-branch data. Require abuse cases and security review for new privileged flows. |
| **A07 Authentication Failures** | Add and test login throttling, credential stuffing protections, safe recovery/rotation, generic errors, session revocation, and strong production secrets. Define MFA for central superadmin/operator access before production. |
| **A08 Software or Data Integrity Failures** | Protect CI, migrations, dependency updates, and deploy artifacts. Verify operation IDs and idempotency at central; authenticate agents; validate sync data; define backup integrity and restore tests. |
| **A09 Security Logging & Alerting Failures** | Centralize and protect audit logs; define retention, access, clock handling, and alerts for repeated login failures, permission denials, token misuse, and unusual admin actions. Test delivery and failure modes without logging credentials. |
| **A10 Mishandling of Exceptional Conditions** | Bound bodies, concurrency, retries, and timeouts. Avoid panic/unwrap on request data; fail closed; return generic external errors with correlation IDs; test database/network outages and partial sync failures. |

## OWASP API Security Top 10:2023 mapping

| Risk | Fieldwork control |
| --- | --- |
| **API1 BOLA** | Every ID-based lookup/update/delete must verify the record belongs to the authenticated user/branch. Test IDs from another branch. |
| **API2 Broken Authentication** | Harden login and agent credential lifecycle; rate-limit auth; revoke sessions/tokens; protect cookies and bearer credentials. |
| **API3 Broken Object Property Level Authorization** | Use explicit request/response DTOs and allowlists. Do not bind arbitrary JSON to persistence models. Prevent role, branch, status, or owner fields from being modified outside authorized flows. |
| **API4 Unrestricted Resource Consumption** | Set body, list, pagination, upload, connection, timeout, and rate limits. Measure expensive Argon2 and sync workloads under contention. |
| **API5 Broken Function Level Authorization** | Maintain a route-to-permission matrix and negative tests for every privileged handler. Superadmin routes must reject branch credentials. |
| **API6 Unrestricted Access to Sensitive Business Flows** | Protect inventory consumption, identity changes, retries, and branch management against automation and abuse; define business limits and anomaly signals. |
| **API7 Server Side Request Forgery** | Keep upstream URLs deployment-controlled and validated. Never proxy a caller-supplied arbitrary URL; restrict egress in production. |
| **API8 Security Misconfiguration** | Harden ingress, CORS, headers, TLS, errors, service exposure, and development-only routes. Scan deployed configuration, not just source files. |
| **API9 Improper Inventory Management** | Maintain an authoritative route/version/service inventory, owner, exposure, authentication, and deprecation date. Remove unused endpoints and Compose services. |
| **API10 Unsafe Consumption of APIs** | Validate central responses and agent inputs; set timeouts and size limits; do not assume an authenticated upstream is trustworthy or perfectly formed. |

## Release checklist

### Identity, sessions, and authorization

- [ ] All routes are inventoried as public, agent-authenticated, user-session
  authenticated, or superadmin-only; each has a named permission.
- [ ] Cross-branch tests cover GET/list, create, update, delete, audit, inventory,
  and every nested object identifier.
- [ ] Authentication endpoints have bounded request sizes, constant/generic
  failure responses, rate limits, monitoring, and tested recovery procedures.
- [ ] Session expiry/revocation is checked on every protected request. Cookie
  flags and CSRF protections are verified through the deployed ingress.
- [ ] Central superadmin access has MFA or an equivalent controlled operator
  workflow, separate identities, audited use, rotation, and emergency revocation.
- [ ] Agent credentials are uniquely scoped, rotated without unsafe downtime,
  and never appear in browser responses, logs, images, or source control.

### APIs, data, and resilience

- [ ] Each JSON DTO has documented size, range, enum, and ownership constraints.
- [ ] Every list is bounded and every costly operation has concurrency/time limits.
- [ ] Errors do not expose SQL, internals, secrets, or cross-tenant existence.
- [ ] Offline caches/outboxes have retention and deletion rules; local device and
  backup access is controlled. Revocation limitations are shown to operators.
- [ ] AI requests are allowlisted, minimized/coarsened before egress, and tested
  to contain no descriptions, raw errors, names, emails, or identifiers.
  Provider data-processing terms, retention, location, and fallback eligibility
  are reviewed for each data class.
- [ ] Database backups are encrypted, access-controlled, monitored, and restore
  tested. Production TLS and at-rest encryption are verified at deployment.
- [ ] Audit logs are tamper-resistant enough for the threat model, access
  controlled, retained by policy, and monitored with actionable alerts.

### Build, deploy, and operations

- [ ] CI includes Rust/frontend dependency auditing, secret scanning, SAST,
  container/image scanning, and a documented triage/exception process.
- [ ] GitHub Actions use minimal permissions and immutable action references;
  release artifacts and deployment credentials are protected.
- [ ] Production images run as non-root, use pinned/minimal images, have health
  checks, and expose only required ports.
- [ ] Production ingress enforces TLS, HSTS, CSP, `X-Content-Type-Options`,
  `Referrer-Policy`, and an appropriate `frame-ancestors` policy. Do not copy
  headers blindly; validate the real application and proxy chain.
- [ ] Security incidents have an owner, contact path, evidence-preservation
  process, credential-revocation steps, and recovery procedure.
- [ ] Run dependency review and a scoped DAST/penetration test before production
  and after significant auth/authorization changes.

## Development network-fault controls

Toxiproxy is the fault-injection component. Its proxy is declared in
`infrastructure/toxiproxy/toxiproxy.json` and loaded by the Compose service;
`make faults` and `make faults-stop` select/recreate the appropriate Compose
configuration without imperative proxy creation.

The fault API is intentionally unauthenticated for local development. It must
never be enabled in a shared or production deployment. Keep its published admin
port on loopback, do not publish it through a production ingress, and ensure the
development UI/route is excluded from production builds. If fault scenarios grow
to a larger suite, prefer declarative named scenarios and isolated Compose
profiles over introducing a separate CLI or orchestrator.

## Audit workflow

For each security-sensitive change:

1. Describe the data, actor, trust boundary, abuse case, and failure mode.
2. Link affected ASVS 5.0.0 and API Security Top 10 controls in the change.
3. Add positive **and negative** authorization/validation tests.
4. Review logs, errors, secrets, migrations, dependencies, and deployment
   configuration—not only the source function.
5. Record residual risks with owner and review date; do not mark a control
   “implemented” based only on a UI restriction.

## References

- [OWASP Top 10:2025](https://owasp.org/Top10/2025/)
- [OWASP ASVS project and stable releases](https://owasp.org/www-project-application-security-verification-standard/)
- [OWASP API Security Top 10:2023](https://owasp.org/API-Security/editions/2023/en/0x11-t10/)
- [OWASP Cheat Sheet Series](https://cheatsheetseries.owasp.org/)
- [OWASP Developer Guide: ASVS](https://devguide.owasp.org/en/03-requirements/05-asvs/)
