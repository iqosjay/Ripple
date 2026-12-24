-- Demo identities stay separate from email registration and operator login labels.
CREATE TABLE ripple_demo_profiles (
    user_id INT NOT NULL PRIMARY KEY,
    profile BLOB NOT NULL,
    CHECK (user_id > 0)
) ENGINE=InnoDB;

CREATE TABLE ripple_profile_operations (
    user_id INT NOT NULL,
    operation_id BINARY(16) NOT NULL,
    request_digest BINARY(32) NOT NULL,
    PRIMARY KEY (user_id, operation_id),
    FOREIGN KEY (user_id) REFERENCES ripple_demo_profiles (user_id)
) ENGINE=InnoDB;
