CREATE TABLE received_operations (
    operation_id UUID PRIMARY KEY,
    branch_id TEXT NOT NULL,
    sequence BIGINT NOT NULL,
    operation_type TEXT NOT NULL,
    payload JSONB NOT NULL,
    outcome TEXT NOT NULL,
    received_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (branch_id, sequence)
);

CREATE TABLE work_orders (
    id UUID PRIMARY KEY,
    branch_id TEXT NOT NULL,
    description TEXT NOT NULL,
    source_sequence BIGINT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
