CREATE TABLE branches (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    city TEXT NOT NULL,
    code TEXT NOT NULL UNIQUE,
    enabled BOOLEAN NOT NULL DEFAULT TRUE
);

INSERT INTO branches (id, name, city, code, enabled) VALUES
    ('branch-1', 'Madrid · Centro', 'Madrid', 'MAD', TRUE),
    ('branch-2', 'Valencia · Norte', 'Valencia', 'VLC', TRUE),
    ('branch-3', 'Bilbao · Taller', 'Bilbao', 'BIO', TRUE)
ON CONFLICT (id) DO NOTHING;
