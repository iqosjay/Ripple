-- MySQL names the sole unnamed check in 0003 ripple_sessions_chk_1.
-- Keep both existing platform slots and their tokens intact during this atomic ALTER.
ALTER TABLE ripple_sessions
    DROP CHECK ripple_sessions_chk_1,
    ADD CONSTRAINT ripple_sessions_platform CHECK (platform IN (1, 2, 3));
