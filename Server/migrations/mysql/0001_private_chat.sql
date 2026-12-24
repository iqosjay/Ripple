-- MySQL 8.4. Apply once in a new, dedicated schema before starting the server.
-- A single private conversation currently contributes all events for both accounts.
CREATE TABLE ripple_conversations (
    conversation_id BIGINT NOT NULL,
    low_user_id INT NOT NULL,
    high_user_id INT NOT NULL,
    last_message_id BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (conversation_id),
    CHECK (low_user_id > 0 AND high_user_id > low_user_id),
    CHECK (conversation_id = (high_user_id << 32) + low_user_id),
    CHECK (last_message_id >= 0)
) ENGINE=InnoDB;

CREATE TABLE ripple_messages (
    conversation_id BIGINT NOT NULL,
    message_id BIGINT NOT NULL,
    sender_id INT NOT NULL,
    client_message_id BINARY(16) NOT NULL,
    created_at_ms BIGINT NOT NULL,
    body BLOB NOT NULL,
    PRIMARY KEY (conversation_id, message_id),
    UNIQUE KEY ripple_sender_operation (sender_id, client_message_id),
    FOREIGN KEY (conversation_id) REFERENCES ripple_conversations (conversation_id),
    CHECK (message_id > 0 AND sender_id > 0 AND created_at_ms > 0),
    CHECK (OCTET_LENGTH(body) > 0)
) ENGINE=InnoDB;

-- An authorized copy is the durable sync entry for this private message.
-- Keep the per-account cursor distinct from delivery and read receipts.
CREATE TABLE ripple_message_copies (
    user_id INT NOT NULL,
    sync_seq BIGINT NOT NULL,
    conversation_id BIGINT NOT NULL,
    message_id BIGINT NOT NULL,
    PRIMARY KEY (user_id, sync_seq),
    UNIQUE KEY ripple_copy (conversation_id, message_id, user_id),
    FOREIGN KEY (conversation_id, message_id)
        REFERENCES ripple_messages (conversation_id, message_id),
    CHECK (user_id > 0 AND sync_seq > 0)
) ENGINE=InnoDB;
