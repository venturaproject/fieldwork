CREATE TABLE branch_runtime_status (
    branch_id TEXT PRIMARY KEY REFERENCES branches(id) ON DELETE CASCADE,
    last_seen_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_sync_at TIMESTAMPTZ,
    identity_cache_synced_at TIMESTAMPTZ,
    pending_count BIGINT NOT NULL DEFAULT 0,
    rejected_count BIGINT NOT NULL DEFAULT 0,
    roles JSONB NOT NULL DEFAULT '[]'::jsonb
);

CREATE TABLE identity_audit_events (
    id BIGSERIAL PRIMARY KEY,
    event_type TEXT NOT NULL,
    actor_email TEXT,
    actor_branch_id TEXT,
    target_email TEXT,
    detail JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX identity_audit_events_created_idx
    ON identity_audit_events(created_at DESC, id DESC);
