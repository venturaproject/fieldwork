CREATE TABLE inventory_items (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    unit TEXT NOT NULL,
    active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (length(trim(name)) BETWEEN 1 AND 120),
    CHECK (length(trim(unit)) BETWEEN 1 AND 40)
);

CREATE TABLE branch_inventory_quotas (
    branch_id TEXT NOT NULL REFERENCES branches(id) ON DELETE CASCADE,
    item_id UUID NOT NULL REFERENCES inventory_items(id) ON DELETE CASCADE,
    quota BIGINT NOT NULL CHECK (quota >= 0),
    PRIMARY KEY (branch_id, item_id)
);

CREATE TABLE inventory_consumptions (
    id UUID PRIMARY KEY,
    branch_id TEXT NOT NULL REFERENCES branches(id),
    item_id UUID NOT NULL REFERENCES inventory_items(id),
    quantity BIGINT NOT NULL CHECK (quantity > 0),
    source_sequence BIGINT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (branch_id, source_sequence)
);

CREATE INDEX inventory_consumptions_branch_item_idx
    ON inventory_consumptions(branch_id, item_id);
