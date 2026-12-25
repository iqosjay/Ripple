-- Both realms use the same schema. Existing groups have no description or avatar.
ALTER TABLE ripple_groups
    ADD COLUMN description VARBINARY(1024) NOT NULL DEFAULT '',
    ADD COLUMN avatar_id BINARY(16) NULL,
    ADD COLUMN avatar_jpeg MEDIUMBLOB NULL,
    ADD CONSTRAINT ripple_group_avatar_pair CHECK (
        (avatar_id IS NULL AND avatar_jpeg IS NULL) OR
        (avatar_id IS NOT NULL AND avatar_jpeg IS NOT NULL AND OCTET_LENGTH(avatar_jpeg) BETWEEN 1 AND 262144)
    );
