CREATE TABLE branch_security_events (
    id BIGSERIAL PRIMARY KEY,
    event_id TEXT NOT NULL UNIQUE,
    branch_id TEXT NOT NULL REFERENCES branches(id) ON DELETE CASCADE,
    event_type TEXT NOT NULL,
    actor_email TEXT,
    detail JSONB NOT NULL DEFAULT '{}'::jsonb,
    occurred_at TIMESTAMPTZ NOT NULL,
    received_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX branch_security_events_occurred_idx
    ON branch_security_events(occurred_at DESC, id DESC);
