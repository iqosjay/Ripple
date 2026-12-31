-- Run after schema creation as an administrator. Use an existing dedicated local principal.
GRANT SELECT, INSERT ON ripple_layer1.ripple_accounts TO 'ripple_layer1'@'127.0.0.1';
GRANT UPDATE (password_hash) ON ripple_layer1.ripple_accounts TO 'ripple_layer1'@'127.0.0.1';
GRANT SELECT, INSERT ON ripple_layer1.ripple_message_events TO 'ripple_layer1'@'127.0.0.1';
GRANT SELECT, INSERT ON ripple_layer1.ripple_delete_operations TO 'ripple_layer1'@'127.0.0.1';
GRANT SELECT, INSERT ON ripple_layer1.ripple_group_messages TO 'ripple_layer1'@'127.0.0.1';
GRANT SELECT, INSERT ON ripple_layer1.ripple_group_operations TO 'ripple_layer1'@'127.0.0.1';
GRANT SELECT, INSERT ON ripple_layer1.ripple_group_reads TO 'ripple_layer1'@'127.0.0.1';
GRANT SELECT, INSERT ON ripple_layer1.ripple_profile_operations TO 'ripple_layer1'@'127.0.0.1';

GRANT SELECT, INSERT, UPDATE ON ripple_layer1.ripple_auth_keys TO 'ripple_layer1'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE ON ripple_layer1.ripple_contact_locks TO 'ripple_layer1'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE ON ripple_layer1.ripple_contacts TO 'ripple_layer1'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE ON ripple_layer1.ripple_profiles TO 'ripple_layer1'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE ON ripple_layer1.ripple_profile_access TO 'ripple_layer1'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE ON ripple_layer1.ripple_conversations TO 'ripple_layer1'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE ON ripple_layer1.ripple_messages TO 'ripple_layer1'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE ON ripple_layer1.ripple_bot_jobs TO 'ripple_layer1'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE ON ripple_layer1.ripple_bot_chats TO 'ripple_layer1'@'127.0.0.1';
GRANT SELECT, INSERT, DELETE ON ripple_layer1.ripple_bot_turns TO 'ripple_layer1'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE ON ripple_layer1.ripple_message_copies TO 'ripple_layer1'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE ON ripple_layer1.ripple_dialogs TO 'ripple_layer1'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE ON ripple_layer1.ripple_group_actors TO 'ripple_layer1'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE ON ripple_layer1.ripple_groups TO 'ripple_layer1'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE ON ripple_layer1.ripple_group_periods TO 'ripple_layer1'@'127.0.0.1';

GRANT SELECT, INSERT, DELETE, UPDATE (public_key,access_tag,refresh_tag,previous_tag,expires_ms,refresh_expires_ms,sealed) ON ripple_layer1.ripple_sessions TO 'ripple_layer1'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE, DELETE ON ripple_layer1.ripple_history_transfers TO 'ripple_layer1'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE, DELETE ON ripple_layer1.ripple_history_grants TO 'ripple_layer1'@'127.0.0.1';
GRANT SELECT, INSERT, DELETE ON ripple_layer1.ripple_group_requests TO 'ripple_layer1'@'127.0.0.1';
GRANT SELECT, INSERT, DELETE ON ripple_layer1.ripple_profile_outbox TO 'ripple_layer1'@'127.0.0.1';

GRANT SELECT, INSERT, UPDATE, DELETE ON ripple_layer1.ripple_challenges TO 'ripple_layer1'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE, DELETE ON ripple_layer1.ripple_mail_limits TO 'ripple_layer1'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE, DELETE ON ripple_layer1.ripple_files TO 'ripple_layer1'@'127.0.0.1';
GRANT SELECT, INSERT, UPDATE, DELETE ON ripple_layer1.ripple_send_queue TO 'ripple_layer1'@'127.0.0.1';
GRANT SELECT, UPDATE ON ripple_layer1.ripple_send_capacity TO 'ripple_layer1'@'127.0.0.1';
