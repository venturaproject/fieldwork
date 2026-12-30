ALTER TABLE branch_security_events
    DROP CONSTRAINT branch_security_events_event_id_key;

ALTER TABLE branch_security_events
    ADD CONSTRAINT branch_security_events_branch_event_key
    UNIQUE (branch_id, event_id);
