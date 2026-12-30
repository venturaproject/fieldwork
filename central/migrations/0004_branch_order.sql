ALTER TABLE branches
    ADD COLUMN sort_order INTEGER NOT NULL DEFAULT 9999;

UPDATE branches
SET sort_order = CASE id
    WHEN 'branch-1' THEN 0
    WHEN 'branch-2' THEN 1
    WHEN 'branch-3' THEN 2
    ELSE 9999
END;
