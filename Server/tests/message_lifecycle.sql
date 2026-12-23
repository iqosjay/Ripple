-- Run with psql -v ON_ERROR_STOP=1 against a disposable, migrated test database.
-- Explicit fixture keys avoid advancing identity sequences outside the rollback.
BEGIN;
DO $test$
DECLARE
  sender integer := 1 + floor(random() * 1000000000)::integer;
  peer integer := 1000000001 + floor(random() * 1000000000)::integer;
  chat bigint := (peer::bigint << 32) | sender::bigint;
  first_id uuid := gen_random_uuid();
  body bytea := uuid_send(gen_random_uuid());
  first_time timestamptz;
  retry record;
  read_ids bigint[];
  recipients integer;
  replay smallint[];
BEGIN
  INSERT INTO ripple.accounts (user_id, email_lookup, email_ciphertext, profile_ciphertext)
    OVERRIDING SYSTEM VALUE VALUES
    (sender, sha256(uuid_send(gen_random_uuid())), body, body),
    (peer, sha256(uuid_send(gen_random_uuid())), body, body);
  INSERT INTO ripple.contact_requests (application_id, applicant_id, target_id, decision, decided_at)
    OVERRIDING SYSTEM VALUE VALUES (chat, sender, peer, true, clock_timestamp());
  INSERT INTO ripple.conversations (conversation_id, low_id, high_id) VALUES (chat, sender, peer);

  SELECT sent_at INTO STRICT first_time FROM ripple.send_message(sender, chat, first_id, sha256(body), 1, body);
  SELECT * INTO STRICT retry FROM ripple.send_message(sender, chat, first_id, sha256(body), 1, body);
  IF retry.message_id <> 1 OR retry.sent_at IS DISTINCT FROM first_time THEN
    RAISE EXCEPTION 'Duplicate send did not return the original acknowledgment';
  END IF;
  FOR i IN 2..3 LOOP
    PERFORM ripple.send_message(sender, chat, gen_random_uuid(), sha256(body), 1, body);
  END LOOP;

  -- A second device repeats the same read. Message 2 must remain unread.
  PERFORM ripple.record_receipts(peer, chat, ARRAY[1, 3]::bigint[], true);
  PERFORM ripple.record_receipts(peer, chat, ARRAY[3, 1]::bigint[], true);
  SELECT count(*), array_agg(message_id ORDER BY message_id) FILTER (WHERE read_at IS NOT NULL AND recipient_id = peer)
    INTO recipients, read_ids FROM ripple.author_receipts
    WHERE user_id = sender AND conversation_id = chat;
  IF recipients <> 3 OR read_ids IS DISTINCT FROM ARRAY[1, 3]::bigint[] THEN
    RAISE EXCEPTION 'Expected one recipient per message and reads only for 1 and 3';
  END IF;

  PERFORM ripple.delete_messages(sender, chat, ARRAY[1]::bigint[]);
  PERFORM ripple.send_message(sender, chat, first_id, sha256(body), 1, body);
  SELECT array_agg(kind ORDER BY sync_seq) INTO replay FROM ripple.read_sync(sender, 0, 256);
  -- Both the old creation and its receipt must replay as deletions, preserving sequence numbers.
  IF replay IS DISTINCT FROM ARRAY[3, 1, 1, 3, 2, 3]::smallint[]
     OR EXISTS (SELECT 1 FROM ripple.visible_messages WHERE user_id = sender AND conversation_id = chat AND message_id = 1) THEN
    RAISE EXCEPTION 'Replay or retry restored a deleted copy or duplicated events';
  END IF;
  IF NOT EXISTS (
    SELECT 1 FROM ripple.visible_messages
    WHERE user_id = peer AND conversation_id = chat AND message_id = 1 AND read_at IS NOT NULL AND body_ciphertext = body
  ) THEN
    RAISE EXCEPTION 'Deleting the sender copy affected the recipient';
  END IF;
END;
$test$;
ROLLBACK;
