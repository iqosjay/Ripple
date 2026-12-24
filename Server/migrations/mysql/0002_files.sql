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
    PRIMARY KEY (upload_id),
    UNIQUE KEY ripple_file_operation (user_id, operation_id),
    UNIQUE KEY ripple_file_publication (file_id),
    KEY ripple_file_expiry (file_id, last_activity_ms),
    CHECK (user_id > 0),
    CHECK (size_bytes BETWEEN 1 AND 16777216),
    CHECK (next_offset <= size_bytes),
    CHECK (next_offset = size_bytes OR MOD(next_offset, 65536) = 0),
    CHECK (file_id IS NULL OR (operation_id IS NOT NULL AND next_offset = size_bytes))
) ENGINE=InnoDB;
