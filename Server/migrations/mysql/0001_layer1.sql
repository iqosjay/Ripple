-- MySQL 8.4. Run once in a new dedicated schema, before starting the Layer 1 server.
-- Application credentials never need DDL, GRANT or access to another schema.

CREATE TABLE ripple_auth_keys (
    slot TINYINT NOT NULL PRIMARY KEY,
    verifier BINARY(32) NOT NULL,
    CHECK (slot = 1)
) ENGINE=InnoDB;

CREATE TABLE ripple_accounts (
    user_id INT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    email_key BINARY(32) NOT NULL UNIQUE,
    email_sealed VARBINARY(512) NOT NULL,
    created_ms BIGINT NOT NULL,
    password_hash VARCHAR(255) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    CONSTRAINT ripple_password_present CHECK (CHAR_LENGTH(password_hash) > 0)
) ENGINE=InnoDB AUTO_INCREMENT=10000;

CREATE TABLE ripple_challenges (
    email_key BINARY(32) NOT NULL,
    purpose TINYINT UNSIGNED NOT NULL CHECK (purpose IN (1, 2)),
    challenge_id BINARY(16) NOT NULL UNIQUE,
    device_id BINARY(16) NOT NULL,
    platform INT NOT NULL,
    operation_id BINARY(16) NOT NULL,
    email_sealed VARBINARY(512) NOT NULL,
    code_tag BINARY(32) NOT NULL,
    attempts TINYINT UNSIGNED NOT NULL,
    expires_ms BIGINT NOT NULL,
    sent BOOLEAN NOT NULL DEFAULT FALSE,
    completed_operation BINARY(32) NULL,
    PRIMARY KEY (email_key, purpose),
    KEY expiration (expires_ms)
) ENGINE=InnoDB;

CREATE TABLE ripple_mail_limits (
    scope_key BINARY(32) NOT NULL PRIMARY KEY,
    starts_ms BIGINT NOT NULL,
    uses_count INT UNSIGNED NOT NULL,
    KEY limit_age (starts_ms)
) ENGINE=InnoDB;

-- The encrypted record contains the credentials needed to replay a lost refresh response.
CREATE TABLE ripple_sessions (
    user_id INT NOT NULL,
    platform INT NOT NULL,
    session_id BINARY(16) NOT NULL UNIQUE,
    login_ms BIGINT NOT NULL,
    device_id BINARY(16) NOT NULL,
    access_tag BINARY(32) NULL UNIQUE,
    refresh_tag BINARY(32) NULL UNIQUE,
    previous_tag BINARY(32) NULL UNIQUE,
    expires_ms BIGINT NOT NULL,
    refresh_expires_ms BIGINT NOT NULL,
    public_key BINARY(32) NULL UNIQUE,
    sealed MEDIUMBLOB NOT NULL,
    PRIMARY KEY (user_id, platform),
    KEY session_expiration (expires_ms),
    CONSTRAINT ripple_sessions_platform CHECK (platform IN (1, 2, 3, 4, 5, 6))
) ENGINE=InnoDB;

-- Approval is tied to two exact logins. A target replacement drops its grants.
CREATE TABLE ripple_history_transfers (
    user_id INT NOT NULL,
    ticket BINARY(16) NOT NULL,
    source INT NOT NULL,
    target INT NOT NULL,
    source_session BINARY(16) NOT NULL,
    target_session BINARY(16) NOT NULL,
    source_key BINARY(32) NOT NULL,
    target_key BINARY(32) NOT NULL,
    created_ms BIGINT NOT NULL,
    expires_ms BIGINT NOT NULL,
    state TINYINT NOT NULL,
    sent BIGINT NOT NULL DEFAULT 0,
    through_seq BIGINT NOT NULL,
    after_seq BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (user_id,ticket),
    KEY recent (user_id,created_ms),
    FOREIGN KEY (user_id) REFERENCES ripple_accounts(user_id),
    CHECK (source <> target AND state BETWEEN 1 AND 5 AND after_seq BETWEEN 0 AND through_seq)
) ENGINE=InnoDB;

CREATE TABLE ripple_contact_locks (
    user_id INT NOT NULL PRIMARY KEY,
    FOREIGN KEY (user_id) REFERENCES ripple_accounts(user_id)
) ENGINE=InnoDB;

CREATE TABLE ripple_contacts (
    application_id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    applicant_id INT NOT NULL,
    target_id INT NOT NULL,
    request_id BINARY(16) NOT NULL,
    decision_id BINARY(16) NULL,
    state TINYINT NOT NULL DEFAULT 1,
    created_ms BIGINT NOT NULL,
    updated_ms BIGINT NOT NULL,
    applicant_remark VARCHAR(32) CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL DEFAULT '',
    target_remark VARCHAR(32) CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL DEFAULT '',
    low_user INT AS (LEAST(applicant_id, target_id)) STORED,
    high_user INT AS (GREATEST(applicant_id, target_id)) STORED,
    active_pair TINYINT AS (IF(state IN (1, 2), 1, NULL)) STORED,
    UNIQUE KEY active_contacts (low_user, high_user, active_pair),
    UNIQUE KEY request_retry (applicant_id, request_id),
    UNIQUE KEY decision_retry (target_id, decision_id),
    KEY incoming (target_id, state),
    KEY outgoing (applicant_id, state),
    CHECK (applicant_id <> target_id AND state IN (1, 2, 3)),
    FOREIGN KEY (applicant_id) REFERENCES ripple_accounts(user_id),
    FOREIGN KEY (target_id) REFERENCES ripple_accounts(user_id)
) ENGINE=InnoDB;

-- The system identity has no usable password. Its ID is outside the human range.
INSERT INTO ripple_accounts(user_id,email_key,email_sealed,created_ms,password_hash)
VALUES (1,UNHEX(REPEAT('00',32)),X'00',1,'!');
INSERT INTO ripple_contact_locks(user_id) VALUES (1);

-- A missing row is the initial public profile at revision 1.
CREATE TABLE ripple_profiles (
    user_id INT NOT NULL PRIMARY KEY,
    nickname VARBINARY(128) NOT NULL,
    profile BLOB NOT NULL,
    FOREIGN KEY (user_id) REFERENCES ripple_accounts(user_id) ON DELETE CASCADE
) ENGINE=InnoDB;

-- Keep the original intent digest for the lifetime of the account.
CREATE TABLE ripple_profile_operations (
    user_id INT NOT NULL,
    method VARBINARY(64) NOT NULL,
    operation_id BINARY(16) NOT NULL,
    digest_version TINYINT UNSIGNED NOT NULL,
    request_digest BINARY(32) NOT NULL,
    PRIMARY KEY (user_id, method, operation_id),
    FOREIGN KEY (user_id) REFERENCES ripple_profiles(user_id) ON DELETE CASCADE,
    CHECK (digest_version > 0)
) ENGINE=InnoDB;

-- A relationship change invalidates reads even if no profile has changed.
CREATE TABLE ripple_profile_access (
    viewer_id INT NOT NULL PRIMARY KEY,
    generation BIGINT NOT NULL,
    FOREIGN KEY (viewer_id) REFERENCES ripple_accounts(user_id) ON DELETE CASCADE,
    CHECK (generation > 0)
) ENGINE=InnoDB;

-- A public revision or a private invalidation, never a profile or an address.
CREATE TABLE ripple_profile_outbox (
    event_id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    subject_id INT NULL,
    revision BIGINT NULL,
    viewer_id INT NULL,
    CHECK ((viewer_id IS NULL AND subject_id IS NOT NULL AND revision IS NOT NULL AND revision > 0)
        OR (viewer_id IS NOT NULL AND subject_id IS NULL AND revision IS NULL)),
    FOREIGN KEY (subject_id) REFERENCES ripple_profiles(user_id),
    FOREIGN KEY (viewer_id) REFERENCES ripple_accounts(user_id)
) ENGINE=InnoDB;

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
    body_erased BOOLEAN NOT NULL DEFAULT FALSE,
    CHECK (NOT body_erased OR OCTET_LENGTH(body) = 32),
    PRIMARY KEY (conversation_id, message_id),
    UNIQUE KEY ripple_sender_operation (sender_id, client_message_id),
    FOREIGN KEY (conversation_id) REFERENCES ripple_conversations (conversation_id),
    CHECK (message_id > 0 AND sender_id > 0 AND created_at_ms > 0),
    CHECK (OCTET_LENGTH(body) > 0)
) ENGINE=InnoDB;

-- A row exists only after disclosure. Consent is per account and never resets the rate limit.
CREATE TABLE ripple_bot_chats (
    user_id INT PRIMARY KEY,
    enabled BOOLEAN NOT NULL DEFAULT FALSE,
    refill_ms BIGINT NOT NULL DEFAULT 0,
    FOREIGN KEY (user_id) REFERENCES ripple_accounts (user_id),
    CHECK (user_id > 1 AND enabled IN (0, 1) AND refill_ms >= 0)
) ENGINE=InnoDB;

-- Only successful, paired model turns can become context. Do not duplicate their contents.
CREATE TABLE ripple_bot_turns (
    conversation_id BIGINT NOT NULL,
    question_id BIGINT NOT NULL,
    answer_id BIGINT NOT NULL,
    PRIMARY KEY (conversation_id, question_id),
    UNIQUE KEY bot_answer (conversation_id, answer_id),
    FOREIGN KEY (conversation_id, question_id) REFERENCES ripple_messages (conversation_id, message_id),
    FOREIGN KEY (conversation_id, answer_id) REFERENCES ripple_messages (conversation_id, message_id),
    CHECK ((conversation_id & 4294967295) = 1 AND question_id < answer_id)
) ENGINE=InnoDB;

-- One slot per user bounds the AI queue across restarts.
-- Queue entries point at the authorized message instead of storing another copy of the prompt.
CREATE TABLE ripple_bot_jobs (
    user_id INT PRIMARY KEY,
    conversation_id BIGINT NOT NULL,
    message_id BIGINT NOT NULL,
    submitted_ms BIGINT NOT NULL,
    state TINYINT NOT NULL,
    KEY bot_work (state, submitted_ms, user_id),
    FOREIGN KEY (user_id) REFERENCES ripple_accounts (user_id),
    FOREIGN KEY (conversation_id, message_id) REFERENCES ripple_messages (conversation_id, message_id),
    CHECK (state IN (0, 1, 2)),
    CHECK (user_id > 1 AND submitted_ms > 0)
) ENGINE=InnoDB;

-- An authorized copy is the durable sync entry for this private message.
-- Keep the per-account cursor distinct from delivery and read receipts.
CREATE TABLE ripple_message_copies (
    user_id INT NOT NULL,
    sync_seq BIGINT NOT NULL,
    conversation_id BIGINT NOT NULL,
    message_id BIGINT NOT NULL,
    PRIMARY KEY (user_id, sync_seq),
    deleted_at_ms BIGINT NULL,
    delivered_at_ms BIGINT NULL,
    read_at_ms BIGINT NULL,
    CHECK (deleted_at_ms IS NULL OR deleted_at_ms > 0),
    CHECK (delivered_at_ms IS NULL OR delivered_at_ms > 0),
    CHECK (read_at_ms IS NULL OR (delivered_at_ms IS NOT NULL AND read_at_ms >= delivered_at_ms)),
    KEY visible_history (user_id, conversation_id, deleted_at_ms, message_id),
    UNIQUE KEY ripple_copy (conversation_id, message_id, user_id),
    FOREIGN KEY (conversation_id, message_id)
        REFERENCES ripple_messages (conversation_id, message_id),
    CHECK (user_id > 0 AND sync_seq > 0)
) ENGINE=InnoDB;

-- Only a recipient-specific HPKE capsule is stored, never a private key or plaintext.
CREATE TABLE ripple_history_grants (
    user_id INT NOT NULL,
    target_session BINARY(16) NOT NULL,
    conversation_id BIGINT NOT NULL,
    message_id BIGINT NOT NULL,
    ticket BINARY(16) NOT NULL,
    source_key BINARY(32) NOT NULL,
    encapsulated BINARY(32) NOT NULL,
    wrapped_key BINARY(48) NOT NULL,
    PRIMARY KEY (target_session,conversation_id,message_id),
    FOREIGN KEY (target_session) REFERENCES ripple_sessions(session_id) ON DELETE CASCADE,
    FOREIGN KEY (conversation_id,message_id,user_id)
        REFERENCES ripple_message_copies(conversation_id,message_id,user_id)
) ENGINE=InnoDB;

CREATE TABLE ripple_message_events (
    user_id INT NOT NULL,
    sync_seq BIGINT NOT NULL,
    conversation_id BIGINT NOT NULL,
    message_id BIGINT NOT NULL,
    event_kind TINYINT NOT NULL,
    PRIMARY KEY (user_id, sync_seq),
    KEY inbox_revision (user_id, conversation_id, sync_seq),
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

CREATE TABLE ripple_dialogs (
    user_id INT NOT NULL,
    conversation_id BIGINT NOT NULL,
    revision BIGINT NOT NULL,
    draft BLOB NOT NULL,
    pinned BOOLEAN NOT NULL DEFAULT FALSE,
    muted BOOLEAN NOT NULL DEFAULT FALSE,
    archived BOOLEAN NOT NULL DEFAULT FALSE,
    hidden_through BIGINT NOT NULL DEFAULT -1,
    PRIMARY KEY(user_id,conversation_id),
    UNIQUE KEY dialog_updates (user_id,revision),
    FOREIGN KEY (user_id) REFERENCES ripple_accounts(user_id),
    CHECK (conversation_id>0 AND revision>0 AND hidden_through>=-1)
) ENGINE=InnoDB;

-- The dedicated object directory is keyed by upload_id. Only a non-NULL file_id
-- publishes the bytes. A NULL operation_id queues an abandoned object for removal.
CREATE TABLE ripple_files (
    upload_id BINARY(16) NOT NULL,
    user_id INT NOT NULL,
    operation_id BINARY(16) NULL,
    file_id BINARY(16) NULL,
    declaration VARBINARY(1024) NOT NULL,
    size_bytes INT UNSIGNED NOT NULL,
    next_offset INT UNSIGNED NOT NULL DEFAULT 0,
    last_activity_ms BIGINT NOT NULL,
    -- Only completed sealed chat uploads awaiting first publication have a lease.
    unclaimed_since_ms BIGINT NULL,
    PRIMARY KEY (upload_id),
    UNIQUE KEY ripple_file_operation (user_id, operation_id),
    UNIQUE KEY ripple_file_publication (file_id),
    KEY ripple_file_expiry (file_id, last_activity_ms),
    KEY ripple_file_unclaimed (unclaimed_since_ms),
    CHECK (unclaimed_since_ms IS NULL OR (unclaimed_since_ms > 0 AND file_id IS NOT NULL)),
    CHECK (user_id > 0),
    CHECK (size_bytes BETWEEN 1 AND 16777216),
    CHECK (next_offset <= size_bytes),
    CHECK (next_offset = size_bytes OR MOD(next_offset, 65536) = 0),
    CHECK (file_id IS NULL OR (operation_id IS NOT NULL AND next_offset = size_bytes))
) ENGINE=InnoDB;

-- Pending work and permanent failure receipts. Success retires the row in the
-- same transaction as the canonical message and both accounts' event streams.
CREATE TABLE ripple_send_queue (
    queue_id BIGINT NOT NULL AUTO_INCREMENT,
    sender_id INT NOT NULL,
    client_message_id BINARY(16) NOT NULL,
    conversation_id BIGINT NOT NULL,
    request_digest BINARY(32) NOT NULL,
    session_id BINARY(16) NULL,
    platform INT NULL,
    body BLOB NULL,
    file_id BINARY(16) NULL,
    accepted_ms BIGINT NOT NULL,
    ready_ms BIGINT NOT NULL,
    attempts INT UNSIGNED NOT NULL DEFAULT 0,
    failure INT NULL,
    PRIMARY KEY (queue_id),
    UNIQUE KEY send_operation (sender_id, client_message_id),
    KEY send_ready (failure, ready_ms, queue_id),
    KEY send_order (conversation_id, failure, queue_id),
    KEY send_file (file_id),
    FOREIGN KEY (file_id) REFERENCES ripple_files(file_id),
    CHECK ((failure IS NULL AND body IS NOT NULL AND session_id IS NOT NULL AND platform IS NOT NULL)
        OR (failure IS NOT NULL AND failure > 0 AND body IS NULL AND file_id IS NULL
            AND session_id IS NULL AND platform IS NULL))
) ENGINE=InnoDB;

-- Reserve capacity atomically across all chats without scanning the queue.
CREATE TABLE ripple_send_capacity (
    slot TINYINT NOT NULL PRIMARY KEY,
    pending_count BIGINT UNSIGNED NOT NULL,
    pending_bytes BIGINT UNSIGNED NOT NULL,
    CHECK (slot = 1)
) ENGINE=InnoDB;
INSERT INTO ripple_send_capacity VALUES (1, 0, 0);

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
    description VARBINARY(1024) NOT NULL DEFAULT '',
    avatar_id BINARY(16) NULL,
    avatar_jpeg MEDIUMBLOB NULL,
    join_policy TINYINT NOT NULL DEFAULT 2,
    CONSTRAINT ripple_group_policy CHECK (join_policy IN (1, 2)),
    CONSTRAINT ripple_group_avatar_pair CHECK (
        (avatar_id IS NULL AND avatar_jpeg IS NULL) OR
        (avatar_id IS NOT NULL AND avatar_jpeg IS NOT NULL AND OCTET_LENGTH(avatar_jpeg) BETWEEN 1 AND 262144)
    ),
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
