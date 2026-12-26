-- Keep each owner's private name on this relationship, separate from public profile data.
-- A new friendship gets fresh defaults even if the same accounts meet again.
ALTER TABLE ripple_contacts
    ADD COLUMN applicant_remark VARCHAR(32) CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL DEFAULT '',
    ADD COLUMN target_remark VARCHAR(32) CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL DEFAULT '';
