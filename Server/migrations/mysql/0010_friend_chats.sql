-- Email database only, after 0001, 0003, 0004, 0007. Each pair shares the private message store.
ALTER TABLE ripple_message_copies
    ADD KEY visible_history (user_id, conversation_id, deleted_at_ms, message_id);
ALTER TABLE ripple_message_events
    ADD KEY inbox_revision (user_id, conversation_id, sync_seq);
