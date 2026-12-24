-- Apply once with the demo server stopped. Existing account cursors remain valid.
-- The private chat lock serializes all writers to the two account streams.
ALTER TABLE ripple_message_copies
    ADD COLUMN deleted_at_ms BIGINT NULL,
    ADD COLUMN delivered_at_ms BIGINT NULL,
    ADD COLUMN read_at_ms BIGINT NULL,
    ADD CHECK (deleted_at_ms IS NULL OR deleted_at_ms > 0),
    ADD CHECK (delivered_at_ms IS NULL OR delivered_at_ms > 0),
    ADD CHECK (read_at_ms IS NULL OR (delivered_at_ms IS NOT NULL AND read_at_ms >= delivered_at_ms));

-- After the last copy is revoked, replace the serialized body with a SHA-256
-- fingerprint so an old send retry can be checked without restoring the content.
ALTER TABLE ripple_messages
    ADD COLUMN body_erased BOOLEAN NOT NULL DEFAULT FALSE,
    ADD CHECK (NOT body_erased OR OCTET_LENGTH(body) = 32);

-- Each entry references a copy. Never duplicate plaintext in the event log.
-- 1 = message, 2 = receipt, 3 = deletion.
CREATE TABLE ripple_message_events (
    user_id INT NOT NULL,
    sync_seq BIGINT NOT NULL,
    conversation_id BIGINT NOT NULL,
    message_id BIGINT NOT NULL,
    event_kind TINYINT NOT NULL,
    PRIMARY KEY (user_id, sync_seq),
    FOREIGN KEY (conversation_id, message_id, user_id)
        REFERENCES ripple_message_copies (conversation_id, message_id, user_id),
    CHECK (sync_seq > 0 AND event_kind IN (1, 2, 3))
) ENGINE=InnoDB;

CREATE TABLE ripple_delete_operations (
    user_id INT NOT NULL,
    operation_id BINARY(16) NOT NULL,
    request_digest BINARY(32) NOT NULL,
    PRIMARY KEY (user_id, operation_id),
    CHECK (user_id > 0)
) ENGINE=InnoDB;

INSERT INTO ripple_message_events (user_id, sync_seq, conversation_id, message_id, event_kind)
    SELECT user_id, sync_seq, conversation_id, message_id, 1 FROM ripple_message_copies;
