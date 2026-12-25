-- Apply once in each database that hosts group conversations. The realm comes from the listener.
CREATE TABLE ripple_group_actors (
    realm TINYINT NOT NULL,
    user_id INT NOT NULL,
    PRIMARY KEY (realm, user_id)
) ENGINE=InnoDB;

CREATE TABLE ripple_groups (
    group_id INT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    realm TINYINT NOT NULL,
    owner_id INT NOT NULL,
    name VARBINARY(128) NOT NULL,
    revision BIGINT NOT NULL DEFAULT 1,
    last_id BIGINT NOT NULL DEFAULT 0,
    dissolved BOOLEAN NOT NULL DEFAULT FALSE,
    CHECK (realm IN (1, 2) AND owner_id > 0 AND last_id >= 0 AND revision > 0)
) ENGINE=InnoDB AUTO_INCREMENT=100001;

CREATE TABLE ripple_group_periods (
    period_id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    group_id INT NOT NULL,
    user_id INT NOT NULL,
    nickname VARBINARY(128) NOT NULL,
    joined_ms BIGINT NOT NULL,
    first_id BIGINT NOT NULL,
    until_id BIGINT NULL,
    muted BOOLEAN NOT NULL DEFAULT FALSE,
    active_user INT GENERATED ALWAYS AS (IF(until_id IS NULL, user_id, NULL)) STORED,
    UNIQUE KEY one_active_member (group_id, active_user),
    KEY member_groups (user_id, until_id, group_id),
    KEY history_range (group_id, user_id, first_id, until_id),
    FOREIGN KEY (group_id) REFERENCES ripple_groups(group_id),
    CHECK (first_id > 0 AND (until_id IS NULL OR until_id >= first_id))
) ENGINE=InnoDB;

CREATE TABLE ripple_group_messages (
    group_id INT NOT NULL,
    message_id BIGINT NOT NULL,
    sender_id INT NOT NULL,
    client_id BINARY(16) NOT NULL,
    sent_ms BIGINT NOT NULL,
    body BLOB NOT NULL,
    PRIMARY KEY (group_id, message_id),
    FOREIGN KEY (group_id) REFERENCES ripple_groups(group_id)
) ENGINE=InnoDB;

-- Record only the request digest and typed acknowledgement. Message bodies stay in the message table.
CREATE TABLE ripple_group_operations (
    realm TINYINT NOT NULL,
    user_id INT NOT NULL,
    operation_id BINARY(16) NOT NULL,
    request_digest BINARY(32) NOT NULL,
    response BLOB NOT NULL,
    PRIMARY KEY (realm, user_id, operation_id)
) ENGINE=InnoDB;
