-- The service identity is outside the human AUTO_INCREMENT range. No mailbox or password can authenticate it.
INSERT INTO ripple_accounts(user_id,email_key,email_sealed,created_ms,password_hash)
VALUES (1,UNHEX(REPEAT('00',32)),X'00',1,'!');

INSERT INTO ripple_contact_locks(user_id)
SELECT a.user_id FROM ripple_accounts a LEFT JOIN ripple_contact_locks l ON l.user_id=a.user_id WHERE l.user_id IS NULL;

INSERT INTO ripple_contacts(applicant_id,target_id,request_id,state,created_ms,updated_ms)
SELECT 1,user_id,UNHEX(LPAD(HEX(user_id),32,'0')),2,created_ms,created_ms FROM ripple_accounts WHERE user_id<>1;

-- Each row is private to its owner, including empty draft tombstones. Use the contact lock to allocate revisions.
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
