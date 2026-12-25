-- Email database only. Apply after the backed-up test accounts and challenges are retired.
-- The CHECK also prevents legacy rows from being silently assigned an empty credential.
ALTER TABLE ripple_accounts
    ADD COLUMN password_hash VARCHAR(255) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    ADD CONSTRAINT ripple_password_present CHECK (CHAR_LENGTH(password_hash) > 0);

ALTER TABLE ripple_challenges
    ADD COLUMN registration_operation BINARY(16) NULL;
