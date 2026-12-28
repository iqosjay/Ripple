-- Preserve the open policy of existing rooms. New rooms specify the creation policy.
ALTER TABLE ripple_groups ADD COLUMN join_policy TINYINT NOT NULL DEFAULT 1,
    ADD CONSTRAINT ripple_group_policy CHECK (join_policy IN (1, 2));

-- Only pending requests live here. Operation replays retain the original decision.
CREATE TABLE ripple_group_requests (
    application_id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    group_id INT NOT NULL,
    user_id INT NOT NULL,
    nickname VARBINARY(128) NOT NULL,
    requested_ms BIGINT NOT NULL,
    UNIQUE KEY one_pending_request (group_id, user_id),
    KEY pending_by_user (user_id, group_id),
    FOREIGN KEY (group_id) REFERENCES ripple_groups(group_id)
) ENGINE=InnoDB;

CREATE TABLE ripple_group_reads (
    group_id INT NOT NULL,
    message_id BIGINT NOT NULL,
    user_id INT NOT NULL,
    read_ms BIGINT NOT NULL,
    PRIMARY KEY (group_id, message_id, user_id),
    KEY member_reads (group_id, user_id, message_id),
    FOREIGN KEY (group_id, message_id) REFERENCES ripple_group_messages(group_id, message_id)
) ENGINE=InnoDB;
