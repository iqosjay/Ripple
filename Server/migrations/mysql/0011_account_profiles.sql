-- Account rows are created on the first edit. Never copy private email fields.
CREATE TABLE ripple_profiles (
    user_id INT NOT NULL PRIMARY KEY,
    nickname VARBINARY(128) NOT NULL,
    profile BLOB NOT NULL,
    FOREIGN KEY (user_id) REFERENCES ripple_accounts(user_id)
) ENGINE=InnoDB;

CREATE TABLE ripple_profile_operations (
    user_id INT NOT NULL,
    operation_id BINARY(16) NOT NULL,
    request_digest BINARY(32) NOT NULL,
    PRIMARY KEY (user_id, operation_id),
    FOREIGN KEY (user_id) REFERENCES ripple_profiles(user_id)
) ENGINE=InnoDB;
