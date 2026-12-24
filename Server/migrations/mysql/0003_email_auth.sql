-- Apply once to a dedicated MySQL 8.4 database. Email mode is isolated from demo identities.
CREATE TABLE ripple_auth_keys (
    slot TINYINT NOT NULL PRIMARY KEY,
    verifier BINARY(32) NOT NULL,
    CHECK (slot = 1)
) ENGINE=InnoDB;

CREATE TABLE ripple_accounts (
    user_id INT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    email_key BINARY(32) NOT NULL UNIQUE,
    email_sealed VARBINARY(512) NOT NULL,
    created_ms BIGINT NOT NULL
) ENGINE=InnoDB AUTO_INCREMENT=10000;

CREATE TABLE ripple_challenges (
    email_key BINARY(32) NOT NULL PRIMARY KEY,
    challenge_id BINARY(16) NOT NULL UNIQUE,
    device_id BINARY(16) NOT NULL,
    platform INT NOT NULL,
    operation_id BINARY(16) NOT NULL,
    email_sealed VARBINARY(512) NOT NULL,
    code_tag BINARY(32) NOT NULL,
    attempts TINYINT UNSIGNED NOT NULL,
    expires_ms BIGINT NOT NULL,
    sent BOOLEAN NOT NULL DEFAULT FALSE,
    login_operation BINARY(16) NULL,
    session_id BINARY(16) NULL,
    registered BOOLEAN NOT NULL DEFAULT FALSE,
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
    device_id BINARY(16) NOT NULL,
    access_tag BINARY(32) NULL UNIQUE,
    refresh_tag BINARY(32) NULL UNIQUE,
    previous_tag BINARY(32) NULL UNIQUE,
    expires_ms BIGINT NOT NULL,
    sealed MEDIUMBLOB NOT NULL,
    PRIMARY KEY (user_id, platform),
    KEY session_expiration (expires_ms),
    CHECK (platform IN (1, 2))
) ENGINE=InnoDB;
