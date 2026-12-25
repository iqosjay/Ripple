-- Apply only to the email database after 0003. Never expose account mailboxes to a contact.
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
